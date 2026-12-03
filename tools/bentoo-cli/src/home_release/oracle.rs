// SPDX-License-Identifier: MIT
//! Whole original release helper, pin helper and signature reader. Two exact
//! original direct-helper assertion blocks are retained; the release process
//! supervisor and real signing/publication are deliberately not exercised.
use super::{tests::*, *};
use std::{fs, process::Command};
fn compile(tool: &Path, stage: &Path, input: &Path, output: &Path, args: &[String]) {
    let out = Command::new(tool)
        .current_dir(stage)
        .arg(input.strip_prefix(stage).unwrap())
        .args(args)
        .arg(format!(
            "--outfile={}",
            output.strip_prefix(stage).unwrap().display()
        ))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn capture_tree(
    path: &Path,
    v: &str,
    files: &mut serde_json::Map<String, Value>,
    dirs: &mut serde_json::Map<String, Value>,
) {
    let entries = fs::read_dir(path)
        .unwrap()
        .map(Result::unwrap)
        .collect::<Vec<_>>();
    dirs.insert(
        v.into(),
        json!(entries
            .iter()
            .map(|e| e.file_name().into_string().unwrap())
            .collect::<Vec<_>>()),
    );
    for e in entries {
        if e.file_type().unwrap().is_symlink() {
            continue;
        }
        let p = format!("{v}/{}", e.file_name().to_str().unwrap());
        if e.file_type().unwrap().is_dir() {
            capture_tree(&e.path(), &p, files, dirs)
        } else {
            files.insert(p, json!(fs::read(e.path()).unwrap()));
        }
    }
}
fn snippet<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    assert_eq!(source.matches(start).count(), 1);
    let from = source.find(start).unwrap();
    let to = source[from..].find(end).unwrap() + from;
    &source[from..to]
}
fn verify_missing_fixture(path: &Path) {
    let mut current = path;
    loop {
        match fs::symlink_metadata(current) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => current = current.parent().unwrap(),
            Err(e) => panic!("missing fixture could not be checked: {e}"),
            Ok(meta) => {
                assert!(meta.is_dir(), "missing fixture ancestor must be directory");
                crate::deck_assets::direct(current).unwrap();
                break;
            }
        }
    }
    assert!(matches!(fs::symlink_metadata(path),Err(e)if e.kind()==io::ErrorKind::NotFound));
}
fn sources(root: &Path, stage: &Path, tool: &Path, ctx: &mut Context) {
    fs::write(stage.join("oracle_io.js"), include_str!("oracle_io.js")).unwrap();
    for(name,exports)in[("fs","fs as default,existsSync,lstatSync,mkdirSync,readFileSync,readdirSync,realpathSync,rmSync,statSync"),("path","path as default,dirname,join,resolve"),("url","fileURLToPath,pathToFileURL"),("crypto","createPrivateKey,createPublicKey,sign,verify"),("os","homedir")]{fs::write(stage.join(format!("{name}.mjs")),format!("export {{{exports}}}from './oracle_io.js';")).unwrap();}
    for name in [
        "scripts/home-web-release.mjs",
        "scripts/sign-payload.mjs",
        "scripts/apps.mjs",
        "scripts/lib/directory-keys-pin.mjs",
    ] {
        let input = stage.join("captured").join(name);
        let output = stage.join(name);
        fs::create_dir_all(input.parent().unwrap()).unwrap();
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        let bytes = ctx.snapshot.read(&root.join(name), 1024 * 1024).unwrap();
        fs::write(&input, bytes).unwrap();
        compile(
            tool,
            stage,
            &input,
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
                "--define:Buffer=__oracleBuffer".into(),
            ],
        );
        let source = fs::read_to_string(&output).unwrap();
        let source = if source.starts_with("#!") {
            source.split_once('\n').unwrap().1
        } else {
            &source
        };
        let depth = Path::new(name).components().count() - 1;
        fs::write(output,format!("import{{oracleProcess as __oracleProcess,OracleBuffer as __oracleBuffer}}from {};\n{source}",json!(format!("{}oracle_io.js","../".repeat(depth))))).unwrap();
    }
}
fn translated(v: &Value, root: &Path, w: &Path, to_native: bool) -> Value {
    match v {
        Value::String(s) => {
            let raw_root = root.to_string_lossy().replace('\\', "/");
            let raw_w = w.to_string_lossy().replace('\\', "/");
            // A local Win32 verbatim-disk spelling is not a protocol-relative
            // //?/ URL. Strip only that disk prefix; never reinterpret UNC as
            // a local drive. Normal disk spellings remain usable by real FS IO.
            let host = |raw: &str| {
                if cfg!(windows) && raw.starts_with("//?/") && raw.as_bytes().get(5) == Some(&b':')
                {
                    raw[4..].to_string()
                } else {
                    raw.to_string()
                }
            };
            let actual_root = host(&raw_root);
            let actual_w = host(&raw_w);
            let s = if to_native {
                if s == "/w" || s.starts_with("/w/") {
                    s.replacen("/w", &actual_w, 1)
                } else if s == "/repo" || s.starts_with("/repo/") {
                    s.replacen("/repo", &actual_root, 1)
                } else {
                    s.clone()
                }
            } else {
                s.replace('\\', "/")
                    .replace(&raw_w, "/w")
                    .replace(&actual_w, "/w")
                    .replace(&raw_root, "/repo")
                    .replace(&actual_root, "/repo")
            };
            json!(s)
        }
        Value::Array(a) => Value::Array(
            a.iter()
                .map(|v| translated(v, root, w, to_native))
                .collect(),
        ),
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, v)| (k.clone(), translated(v, root, w, to_native)))
                .collect(),
        ),
        _ => v.clone(),
    }
}
fn event_result(ctx: &mut Context, kind: &str, a: &Value, identity: &Value) -> io::Result<Value> {
    let opts = |v: &Value| serde_json::from_value::<Options>(v.clone()).map_err(invalid);
    let path = |v: &Value| PathBuf::from(v.as_str().unwrap());
    match kind {
        "options" => Ok(json!(home_web_options(
            &serde_json::from_value::<Vec<String>>(a["args"].clone()).map_err(invalid)?,
            &path(&a["site"])
        )?)),
        "key" => {
            let k = a["keyPath"]
                .as_str()
                .map(|p| ctx.snapshot.json(Path::new(p), 64 * 1024))
                .transpose()?;
            Ok(json!(home_web_key(
                k.as_ref(),
                &a["anchor"],
                a["dev"].as_bool().unwrap()
            )?))
        }
        "histories" => Ok(json!(ctx.published_histories(
            &path(&a["site"]),
            &serde_json::from_value::<Vec<App>>(a["apps"].clone()).map_err(invalid)?,
            a["pending"].as_str()
        )?)),
        "build-args" => Ok(json!(home_web_build_args(
            &path(&a["root"]),
            &opts(&a["opts"])?,
            &serde_json::from_value::<Vec<History>>(a["histories"].clone()).map_err(invalid)?,
            a["devKeyFile"].as_str().map(Path::new),
            a["check"].as_bool().unwrap_or(false)
        ))),
        "prepare" => {
            prepare_home_web_out(
                &path(&a["site"]),
                &path(&a["out"]),
                a["published"].as_str().map(Path::new),
            )?;
            Ok(Value::Null)
        }
        "within" => Ok(json!(within(&path(&a[0]), &path(&a[1]))?)),
        "earlier" => Ok(json!(holds_earlier_build(&path(a)))),
        "served-path" => Ok(json!(served_list_path(&path(a)))),
        "served-args" => Ok(json!(served_list_args(
            &path(&a["root"]),
            &path(&a["site"]),
            &opts(&a["opts"])?,
            a["keyPath"].as_str().map(Path::new)
        ))),
        "served-check" => {
            let site = path(&a["site"]);
            let file = served_list_path(&site);
            let held = if ctx.exists(&file)? {
                Some(ctx.snapshot.text(&file, 16 * 1024 * 1024)?)
            } else {
                None
            };
            served_list_check(held.as_deref(), &opts(&a["opts"])?, &a["anchor"])?;
            Ok(Value::Null)
        }
        "identity" => {
            let root = a["root"].as_str().unwrap();
            let item = &identity[root];
            Ok(json!(identity_data_check(
                Some(&opts(&a["opts"])?),
                item.get("value"),
                item["present"].as_bool().unwrap()
            )?))
        }
        _ => Err(invalid(format!("unapproved oracle event {kind}"))),
    }
}
#[test]
#[ignore = "requires native esbuild and Chrome; whole original helper modules, unchanged direct-helper assertions and independent WebCrypto"]
fn complete_home_release_helper_and_original_assertion_blocks_match_native() {
    let root = root();
    let stage = fixture();
    let data = fixture();
    let w = data.path.join("w");
    fs::create_dir_all(w.join("block")).unwrap();
    let mut authority = Context::new(&root).unwrap();
    let real_anchor = authority.snapshot.public_anchor(&root).unwrap();
    let fake = key(8);
    let other = key(9);
    write(&w.join("key.json"), &fake);
    let mut look = other.clone();
    look["public"] = real_anchor.clone();
    write(&w.join("looks.json"), &look);
    for d in [
        "site",
        "published",
        "empty",
        "parent/site",
        "not-build",
        "older/library",
    ] {
        fs::create_dir_all(w.join(d)).unwrap();
    }
    write(
        &w.join("older/build.json"),
        &json!({"frameOrigin":"x","libraryOrigin":"y","dev":true,"testKey":true,"histories":[]}),
    );
    fs::write(w.join("older/library/CANARY"), "retained").unwrap();
    fs::write(w.join("not-build/CANARY"), "retained").unwrap();
    fs::write(w.join("not-folder"), "regular file").unwrap();
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(w.join("site"), w.join("alias")).unwrap();
        std::os::windows::fs::symlink_dir(w.join("site/missing"), w.join("dangling")).unwrap();
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(w.join("site"), w.join("alias")).unwrap();
        std::os::unix::fs::symlink(w.join("site/missing"), w.join("dangling")).unwrap();
    }
    let mut cases = vec![];
    cases.push(json!({"op":"options","args":{"args":["--home-web","--frame-origin","https://frame.example.org","--home-web-out",""],"site":"/w/site"}}));
    cases.push(json!({"op":"options","args":{"args":["--home-web-out",""],"site":"/w/site"}}));
    let mut vopts = json!(options());
    vopts["out"] = json!("/w/output");
    for p in ["/w/older", "/w/not-build", "/w/missing"] {
        cases.push(json!({"op":"earlier","args":p}));
    }
    for (p, d) in [
        ("/w/site/..hw", "/w/site"),
        ("/w/alias/hw", "/w/site"),
        ("/w/dangling/hw", "/w/site"),
        ("/w/empty", "/w/site"),
        ("/w/site/missing", "/w/not-created"),
    ] {
        cases.push(json!({"op":"within","args":[p,d]}));
    }
    for out in [
        "/w/new-output",
        "/w/site/hw",
        "/w/site/..hw",
        "/w/parent",
        "/w/not-build",
        "/w/older",
        "/w/empty",
        "/w/not-folder",
        "/w/published/hw",
    ] {
        cases.push(json!({"op":"prepare","args":{"site":if out=="/w/parent"{"/w/parent/site"}else{"/w/site"},"out":out,"published":"/w/published"}}));
    }
    for first in [true, false] {
        let mut o = vopts.clone();
        o["first"] = json!(first);
        o["dev"] = json!(true);
        o["identity"] = json!(true);
        cases.push(json!({"op":"served-args","args":{"root":"/repo","site":"/w/site","opts":o,"keyPath":"/w/key.json"}}));
    }
    cases.push(json!({"op":"served-path","args":"/w/site"}));
    cases.push(json!({"op":"build-args","args":{"root":"/repo","opts":vopts,"histories":[{"appId":"bento-slides","file":"/w/history.json"}],"devKeyFile":"/w/public.json","check":true}}));
    let payload =
        json!({"type":"bento/home-web/served","v":1,"serial":3,"releases":[]}).to_string();
    let valid = crate::release_artifacts::sign_payload_key_json(&payload, &fake).unwrap();
    let wrong = crate::release_artifacts::sign_payload_key_json(
        &json!({"type":"other","v":1,"serial":3,"releases":[]}).to_string(),
        &fake,
    )
    .unwrap();
    let mut envelopes = vec![valid.clone(), wrong.clone()];
    for (name, held, dev, key_value, first, origin) in [
        (
            "first",
            None,
            true,
            Some(fake["public"].clone()),
            true,
            LIBRARY_ORIGIN,
        ),
        (
            "missing",
            None,
            true,
            Some(fake["public"].clone()),
            false,
            LIBRARY_ORIGIN,
        ),
        (
            "held",
            Some(valid.clone()),
            true,
            Some(fake["public"].clone()),
            false,
            LIBRARY_ORIGIN,
        ),
        (
            "restart",
            Some(valid.clone()),
            true,
            Some(fake["public"].clone()),
            true,
            LIBRARY_ORIGIN,
        ),
        (
            "bad-key",
            Some(valid.clone()),
            true,
            Some(other["public"].clone()),
            false,
            LIBRARY_ORIGIN,
        ),
        (
            "bad-type",
            Some(wrong.clone()),
            true,
            Some(fake["public"].clone()),
            false,
            LIBRARY_ORIGIN,
        ),
        (
            "junk",
            Some("{}".into()),
            true,
            Some(fake["public"].clone()),
            false,
            LIBRARY_ORIGIN,
        ),
        ("dev-production-key", None, true, None, true, LIBRARY_ORIGIN),
        (
            "wrong-origin",
            None,
            false,
            None,
            true,
            "https://elsewhere.example",
        ),
    ] {
        let site = format!("/w/list-{name}");
        // These cases test list presence, not an absent deployment directory.
        // Keep the real site's empty directory so the native read snapshot
        // need not inspect unrelated alias fixtures in their common parent.
        fs::create_dir_all(w.join(format!("list-{name}"))).unwrap();
        if let Some(held) = held {
            let target = w.join(format!("list-{name}/releases/home-web/served.json"));
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(target, held).unwrap();
        }
        let mut o = vopts.clone();
        o["dev"] = json!(dev);
        o["devKey"] = json!(key_value);
        o["first"] = json!(first);
        o["libraryOrigin"] = json!(origin);
        cases.push(
            json!({"op":"served-check","args":{"site":site,"opts":o,"anchor":fake["public"]}}),
        );
    }
    for numeric in ["1.0", "1e0"] {
        let payload = format!(
            "{{\"type\":\"bento/home-web/served\",\"v\":{numeric},\"serial\":3,\"releases\":[]}}"
        );
        let envelope = crate::release_artifacts::sign_payload_key_json(&payload, &fake).unwrap();
        let site = format!("/w/float-{numeric}");
        let target = w.join(format!("float-{numeric}/releases/home-web/served.json"));
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, &envelope).unwrap();
        envelopes.push(envelope);
        let mut o = vopts.clone();
        o["dev"] = json!(true);
        o["devKey"] = fake["public"].clone();
        o["first"] = json!(false);
        cases.push(
            json!({"op":"served-check","args":{"site":site,"opts":o,"anchor":fake["public"]}}),
        );
    }
    let mut identity = serde_json::Map::new();
    for (name, source, value) in [
        (
            "good",
            Some(format!(
                "export const DIRECTORY_KEYS={{'test-1':'{}'}};",
                "A".repeat(87)
            )),
            Some(json!({"test-1":"A".repeat(87)})),
        ),
        (
            "empty",
            Some("export const DIRECTORY_KEYS={};".into()),
            Some(json!({})),
        ),
        ("none", Some("export const OTHER=1;".into()), None),
        (
            "invalid",
            Some("export const DIRECTORY_KEYS={'BAD KID':'bad'};".into()),
            Some(json!({"BAD KID":"bad"})),
        ),
        ("missing", None, None),
    ] {
        let prefix = format!("/w/id-{name}");
        if let Some(text) = &source {
            let p = w.join(format!("id-{name}/kernel/src/directory-keys.ts"));
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        let mut item = json!({"present":source.is_some()});
        if let Some(value) = value {
            item["value"] = value;
        }
        identity.insert(prefix.clone(), item);
        let mut o = vopts.clone();
        o["identity"] = json!(true);
        cases.push(json!({"op":"identity","args":{"root":prefix,"opts":o}}));
    }
    // Three additional decisions over already-admitted fixture paths. The
    // production anchor here is a throwaway public value passed only to the
    // pure helper API; the CLI has no public-anchor override.
    let mut production = vopts.clone();
    production["dev"] = json!(false);
    production["devKey"] = Value::Null;
    production["first"] = json!(false);
    cases.push(json!({"op":"served-check","args":{"site":"/w/list-held","opts":production,"anchor":fake["public"]}}));
    cases.push(
        json!({"op":"key","args":{"keyPath":"/w/key.json","dev":false,"anchor":real_anchor}}),
    );
    let mut disabled = vopts.clone();
    disabled["identity"] = json!(false);
    cases.push(json!({"op":"identity","args":{"root":"/w/id-missing","opts":disabled}}));
    for falsy in [json!(false), json!(0), json!("")] {
        let mut o = vopts.clone();
        o["dev"] = json!(true);
        o["first"] = json!(true);
        o["devKey"] = falsy;
        cases.push(json!({"op":"served-check","args":{"site":"/w/list-first","opts":o,"anchor":fake["public"]}}));
    }
    envelopes.sort();
    envelopes.dedup();
    let (mut files, mut dirs) = (serde_json::Map::new(), serde_json::Map::new());
    capture_tree(&w, "/w", &mut files, &mut dirs);
    files.insert(
        "/repo/kernel/src/update.ts".into(),
        json!(authority
            .snapshot
            .read(&root.join("kernel/src/update.ts"), 16 * 1024 * 1024)
            .unwrap()),
    );
    for (p, names) in [
        ("/", vec!["w", "repo"]),
        ("/repo", vec!["kernel"]),
        ("/repo/kernel", vec!["src"]),
        ("/repo/kernel/src", vec!["update.ts"]),
    ] {
        dirs.insert(p.into(), json!(names));
    }
    let cwd = translated(&json!(std::env::current_dir().unwrap()), &root, &w, false);
    // holdsEarlierBuild deliberately catches ENOENT. Only these exact missing
    // fixtures are declared; unknown caught reads remain independently sticky.
    let missing = ["/w/not-build/build.json", "/w/missing/build.json"];
    for path in missing {
        let actual = translated(&json!(path), &root, &w, true);
        verify_missing_fixture(Path::new(actual.as_str().unwrap()));
    }
    let input = json!({"files":files,"dirs":dirs,"missing":missing,"cwd":cwd,"aliases":{"/w/alias":"/w/site","/w/dangling":"/w/site/missing"},"cases":cases,"envelopes":envelopes,"keys":[fake["public"],other["public"]]});
    let source = String::from_utf8(
        authority
            .snapshot
            .read(&root.join("scripts/test-home-web-build.mjs"), 1024 * 1024)
            .unwrap(),
    )
    .unwrap()
    .replace("\r\n", "\n");
    assert_eq!(
        hash(&source),
        "8159f85b4914ec7fbdffdd5b19cc28b7023bfc14879449ec197364d2e629950d"
    );
    let blocks = snippet(
        &source,
        "{\n  const opt = (args)",
        "\n\nsection('release.mjs --home-web: refusals after seeding",
    );
    let histories = snippet(&source, "{\n  const stage = (name, files)", "\n\n// --- 3.");
    let driver = include_str!("oracle_driver.js")
        .replace("/* ORIGINAL_HELPER_OPTIONS */", blocks)
        .replace("/* ORIGINAL_HELPER_HISTORIES */", histories);
    let tools = crate::deps::prepare(&root).unwrap();
    sources(&root, &stage.path, &tools.esbuild, &mut authority);
    fs::write(stage.path.join("driver.mjs"), driver).unwrap();
    let output = stage.path.join("bundle.mjs");
    let mut args = vec![
        "--bundle".into(),
        "--format=esm".into(),
        "--platform=browser".into(),
        "--tree-shaking=false".into(),
        "--log-level=warning".into(),
        "--metafile=bundle-meta.json".into(),
    ];
    for n in ["fs", "path", "url", "crypto", "os"] {
        args.push(format!("--alias:node:{n}=./{n}.mjs"));
    }
    compile(
        &tools.esbuild,
        &stage.path,
        &stage.path.join("driver.mjs"),
        &output,
        &args,
    );
    let meta: Value =
        serde_json::from_slice(&fs::read(stage.path.join("bundle-meta.json")).unwrap()).unwrap();
    assert!(meta["outputs"]
        .as_object()
        .unwrap()
        .values()
        .all(|v| v["imports"] == json!([])));
    let browser = crate::browser::Browser::launch().unwrap();
    let mut page = browser.page().unwrap();
    page.command("Page.enable", json!({})).unwrap();
    page.command("Runtime.enable", json!({})).unwrap();
    let html = stage.path.join("driver.html");
    fs::write(
        &html,
        "<!doctype html><title>owned home release oracle</title>",
    )
    .unwrap();
    page.command(
        "Page.navigate",
        json!({"url":reqwest::Url::from_file_path(html).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    let script=format!("const mod=await import(URL.createObjectURL(new Blob([{}],{{type:'text/javascript'}})));const value=await mod.exercise({});if(value.denied.length)throw Error('oracle refused '+JSON.stringify(value.denied));__homeSend(value);",json!(fs::read_to_string(output).unwrap()),input);
    let result = crate::home_web_build::bounded_worker(&mut page, &script).unwrap();
    assert_eq!(result["ok"], true, "{result:#}");
    assert_eq!(result["failures"], 0);
    assert_eq!(result["denied"], json!([]));
    assert_eq!(result["checks"],13,"the two unchanged original helper blocks must execute all 13 measured assertions: {result:#}");
    let identity = Value::Object(
        identity
            .into_iter()
            .map(|(k, v)| {
                (
                    translated(&json!(k), &root, &w, true)
                        .as_str()
                        .unwrap()
                        .to_string(),
                    v,
                )
            })
            .collect(),
    );
    let mut ctx = Context::new(&root).unwrap();
    let mut compared = 0;
    for event in result["events"].as_array().unwrap() {
        let kind = event["kind"].as_str().unwrap();
        let a = translated(&event["args"], &root, &w, true);
        match kind {
            "mkdir" => {
                let p = translated(&event["path"], &root, &w, true);
                fs::create_dir_all(p.as_str().unwrap()).unwrap();
                continue;
            }
            "write" => {
                let p = translated(&event["path"], &root, &w, true);
                fs::write(p.as_str().unwrap(), event["text"].as_str().unwrap()).unwrap();
                continue;
            }
            "retained-native-remove" => continue,
            _ => {}
        }
        let expected = event_result(&mut ctx, kind, &a, &identity);
        match expected {
            Ok(value) => {
                assert_eq!(event["ok"], true, "{kind}: {event}");
                assert_eq!(
                    translated(&value, &root, &w, false),
                    event["value"],
                    "{kind}: {a}"
                );
            }
            Err(error) => {
                assert_eq!(event["ok"], false, "{kind}: {a}: {error}");
                if kind == "served-check"
                    && event["error"].as_str().unwrap().contains("does not verify")
                {
                    assert!(error.to_string().contains("does not verify"));
                } else {
                    assert_eq!(
                        translated(&json!(error.to_string()), &root, &w, false),
                        event["error"],
                        "{kind}: {a}"
                    );
                }
            }
        }
        compared += 1;
    }
    // The legacy preparation removed only its virtual output. Native read-only
    // planning retains actual prior files and never cuts/signs a release.
    assert_eq!(
        compared, 64,
        "58 measured decisions plus three branch controls and three JS falsy-key controls must all execute"
    );
    assert_eq!(
        fs::read(w.join("older/library/CANARY")).unwrap(),
        b"retained"
    );
    for path in missing {
        let actual = translated(&json!(path), &root, &w, true);
        verify_missing_fixture(Path::new(actual.as_str().unwrap()));
    }
    authority.verify().unwrap();
    eprintln!(
        "original helper assertions={}, native compared calls={compared}",
        result["checks"]
    );
}
