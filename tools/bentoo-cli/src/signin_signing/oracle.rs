// SPDX-License-Identifier: MIT
//! Complete original signer/library/local-worker sources and the unchanged
//! sign-in section of test-webext-tripwire.ts. The Node process supervisor is
//! outside this test; each process call is matched to a fresh native execution.
use super::{tests::*, *};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{fs, process::Command};
fn compiler(exe: &Path, input: &Path, output: &Path, args: &[String]) {
    let r = Command::new(exe)
        .arg(input)
        .args(args)
        .arg(format!("--outfile={}", output.display()))
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
}
fn bundle(exe: &Path, input: &Path, output: &Path, aliases: &Path) -> String {
    let mut args = vec![
        "--bundle".into(),
        "--format=esm".into(),
        "--platform=browser".into(),
        "--target=chrome120".into(),
        "--tree-shaking=false".into(),
        "--log-level=error".into(),
    ];
    for n in ["fs", "fs/promises", "path", "url", "os", "crypto", "http"] {
        args.push(format!(
            "--alias:node:{n}={}",
            aliases
                .join(format!("{}.mjs", n.replace('/', "-")))
                .display()
        ));
    }
    compiler(exe, input, output, &args);
    fs::read_to_string(output).unwrap()
}
fn originals(root: &Path, stage: &Path, exe: &Path) -> Value {
    fs::create_dir_all(stage.join("scripts/lib")).unwrap();
    fs::create_dir_all(stage.join("server/signin")).unwrap();
    fs::write(
        stage.join("adapter.mjs"),
        format!(
            "{}\n{}",
            include_str!("../home_signing/oracle_adapter.js"),
            include_str!("oracle_adapter_extra.js")
        ),
    )
    .unwrap();
    for (n, exports) in [
        (
            "fs",
            "fs as default,readFileSync,writeFileSync,existsSync,mkdirSync",
        ),
        ("path", "path as default,join,dirname"),
        ("url", "fileURLToPath,pathToFileURL"),
        ("os", "homedir"),
        (
            "crypto",
            "createHash,createPrivateKey,createPublicKey,sign,verify",
        ),
        ("fs-promises", "readFile"),
        ("http", "createServer"),
    ] {
        fs::write(
            stage.join(format!("{n}.mjs")),
            format!("export {{{exports}}} from './adapter.mjs';"),
        )
        .unwrap();
    }
    fs::write(stage.join("fs.mjs"),"import{fs}from './adapter.mjs';export default fs;export const readFileSync=(...a)=>fs.readFileSync(...a),writeFileSync=(...a)=>fs.writeFileSync(...a),existsSync=(...a)=>fs.existsSync(...a),mkdirSync=(...a)=>fs.mkdirSync(...a);").unwrap();
    for name in [
        "scripts/sign-signin-served.mjs",
        "scripts/sign-payload.mjs",
        "scripts/lib/signin-served.mjs",
        "scripts/lib/home-web-served.mjs",
        "server/signin/local.mjs",
    ] {
        let path = stage.join(name);
        compiler(
            exe,
            &root.join(name),
            &path,
            &[
                "--format=esm".into(),
                "--platform=browser".into(),
                "--target=chrome120".into(),
                "--log-level=error".into(),
                format!(
                    "--define:import.meta.url={}",
                    json!(format!("file:///original/{name}"))
                ),
                "--define:process=oracleProcess".into(),
                "--define:Buffer=TestBuffer".into(),
                "--define:Date=OracleDate".into(),
            ],
        );
        let text = fs::read_to_string(&path).unwrap();
        let text = text
            .strip_prefix("#!")
            .and_then(|_| text.split_once('\n').map(|(_, r)| r))
            .unwrap_or(&text);
        let relative = if name.starts_with("server/") || name.contains("/lib/") {
            "../../adapter.mjs"
        } else {
            "../adapter.mjs"
        };
        fs::write(
            path,
            format!("import{{oracleProcess,TestBuffer,OracleDate}}from'{relative}';\n{text}"),
        )
        .unwrap();
    }
    let mut data = json!({});
    for (name, key) in [
        ("scripts/sign-signin-served.mjs", "signer"),
        ("scripts/lib/signin-served.mjs", "library"),
        ("scripts/lib/home-web-served.mjs", "home"),
        ("server/signin/local.mjs", "local"),
    ] {
        data[key] = json!(bundle(
            exe,
            &stage.join(name),
            &stage.join(format!("{key}.bundle.mjs")),
            stage
        ));
    }
    for (name, key) in [
        ("server/signin/src/worker.js", "worker"),
        ("kernel/src/gate1.ts", "gate"),
        ("home/webext/src/tripwire-judge.js", "judge"),
        ("home/webext/src/tripwire-config.js", "configuration"),
    ] {
        let out = stage.join(format!("{key}.bundle.mjs"));
        compiler(
            exe,
            &root.join(name),
            &out,
            &[
                "--bundle".into(),
                "--format=esm".into(),
                "--platform=browser".into(),
                "--log-level=error".into(),
            ],
        );
        data[key] = json!(fs::read_to_string(out).unwrap());
    }
    data
}
fn files_under(dir: &Path, prefix: &str, files: &mut serde_json::Map<String, Value>) {
    for e in fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        let p = format!("{prefix}/{}", e.file_name().to_str().unwrap());
        if e.file_type().unwrap().is_dir() {
            files_under(&e.path(), &p, files)
        } else {
            files.insert(p, json!(fs::read(e.path()).unwrap()));
        }
    }
}
fn fixture_home(f: &Fixture) -> PathBuf {
    let dir = f.stage.path.join("home-build");
    fs::create_dir_all(dir.join("library")).unwrap();
    fs::create_dir_all(dir.join("frame")).unwrap();
    for(name,text)in[("library/index.html","<!doctype html><meta http-equiv=\"Content-Security-Policy\" content=\"script-src 'x'\"><p>hi</p><script>console.log(\"library\")\r\nvar a = 1</script><script src=\"/extra.js\"></script>"),("library/extra.js","void 0"),("library/sw.js","// worker"),("library/_headers","/\n  Content-Security-Policy: default-src 'none'\n  Cache-Control: no-cache\n/index.html\n  Content-Security-Policy: default-src 'none'\n  Cache-Control: no-cache\n"),("frame/frame.html","<!doctype html><script>frame()</script>"),("frame/_headers","/frame.html\n  Content-Security-Policy: sandbox allow-scripts\n/frame\n  Content-Security-Policy: sandbox allow-scripts\n")]{fs::write(dir.join(name),text).unwrap();}
    fs::write(dir.join("build.json"),json!({"libraryOrigin":"https://home.bento.page","frameOrigin":"https://frame.example","testKey":false,"mutant":null,"serviceWorkers":["/sw.js"]}).to_string()).unwrap();
    dir
}
fn map_arg(root: &Path, f: &Fixture, value: &str) -> String {
    if let Some(p) = value.strip_prefix("/fixture/") {
        f.stage.path.join(p).display().to_string()
    } else if let Some(p) = value.strip_prefix("/original/") {
        root.join(p).display().to_string()
    } else {
        value.to_string()
    }
}
fn native_case(
    root: &Path,
    f: &Fixture,
    kind: &str,
    args: &[String],
    at: &str,
) -> (Value, Option<(String, String)>) {
    let mut actual = vec![if kind == "signin" {
        "sign-signin-served"
    } else {
        "sign-home-web-served"
    }
    .to_string()];
    actual.extend(args.iter().map(|a| map_arg(root, f, a)));
    actual.extend(["--at".into(), at.into()]);
    let result = if kind == "signin" {
        plan(&actual, root)
    } else {
        shared::plan(&actual, root)
    };
    let result = result.and_then(|plan| {
        shared::write_plan(root, &plan, Some(&f.stage.path.join("archive"))).map(|_| plan)
    });
    match result {
        Ok(plan) => {
            let output = plan.output.as_ref().unwrap();
            let text = fs::read_to_string(output).unwrap();
            (
                json!({"status":0,"stderr":"","stdout":""}),
                Some((
                    args.windows(2).find(|a| a[0] == "--out").unwrap()[1].clone(),
                    text,
                )),
            )
        }
        Err(e) => (
            json!({"status":e.exit_code,"stderr":e.message,"stdout":""}),
            None,
        ),
    }
}

#[test]
#[ignore = "requires native esbuild/Chrome; complete old sign-in tools, real worker, unchanged related rig section"]
fn original_signin_source_and_related_assertions_match_native_execution() {
    let root = root();
    authorities(&root).unwrap();
    let source = fs::read_to_string(root.join("scripts/test-webext-tripwire.ts"))
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(
        hash(&source),
        "c42589184711c300d40a45b7c016baee669d2b6ddaf45e7a5d21a73cb4e51468"
    );
    for (name, pin) in [
        (
            "server/signin/src/worker.js",
            "1f10082fca89bbfaf483a9cb0d474ae2bbcee791032e3bd5104fbaccb6e60948",
        ),
        (
            "server/signin/local.mjs",
            "d7cf479538669aa35593e55e361679141f33b3201c581fc995754311fc8d02c2",
        ),
    ] {
        assert_eq!(
            hash(
                fs::read_to_string(root.join(name))
                    .unwrap()
                    .replace("\r\n", "\n")
            ),
            pin
        );
    }
    let start = source
        .find("// --- the sign-in host: a list of its own")
        .unwrap();
    let end = source[start..]
        .find("\nconsole.log(`\\n${checks - failures}")
        .unwrap()
        + start;
    let section = &source[start..end];
    let fixture = Fixture::new();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let native = crate::deps::prepare(&root).unwrap();
    let programs = originals(&root, &stage.path, &native.esbuild);
    let home = fixture_home(&fixture);
    let native_release = describe_signin(
        &root,
        &root.join("server/signin"),
        SIGNIN_ORIGIN,
        "2026-11-01T00:00:00.000Z",
    )
    .unwrap()
    .release;
    let home_release = shared::describe_build(&home, "2026-11-01T00:00:00.000Z")
        .unwrap()
        .release;
    let home_list =
        shared::next_served(None, &home_release, "2026-11-01T00:00:00.000Z", &[]).unwrap();
    let mut s = InputSnapshot::new();
    let anchor = s.public_anchor(&root).unwrap();
    let fake = fixture.stage.path.join("fake-release.json");
    fs::write(
        fake,
        json!({"public":anchor,"private":fixture.key_json["private"]}).to_string(),
    )
    .unwrap();
    let out = "/fixture/site/releases/id-signin/served.json";
    let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let base = ["--out", out, "--key", "/fixture/throwaway.json"];
    let mut requested = vec![];
    for tail in [
        vec!["--first"],
        vec!["--dev", "--first"],
        vec!["--first", "--origin", "https://staging.example"],
        vec!["--dev"],
        vec!["--dev", "--first"],
        vec!["--dev", "--held", out],
    ] {
        let mut a = args(&base);
        if requested.len() == 1 || requested.len() == 2 {
            a[3] = "/fixture/fake-release.json".into();
        }
        a.extend(args(&tail));
        requested.push(("signin", a));
    }
    requested.push((
        "home",
        args(&[
            "--build",
            "/fixture/home-build",
            "--out",
            "/fixture/home-genuine.json",
            "--key",
            "/fixture/throwaway.json",
            "--dev",
            "--first",
        ]),
    ));
    requested.push((
        "signin",
        args(&[
            "--out",
            "/fixture/z.json",
            "--key",
            "/fixture/throwaway.json",
            "--dev",
            "--held",
            "/fixture/home-genuine.json",
        ]),
    ));
    let mut files = serde_json::Map::new();
    files_under(
        &root.join("server/signin/public"),
        "/original/server/signin/public",
        &mut files,
    );
    files_under(&home, "/fixture/home-build", &mut files);
    for (name, virtual_name) in [
        (fixture.key.as_path(), "/fixture/throwaway.json"),
        (
            &fixture.stage.path.join("fake-release.json"),
            "/fixture/fake-release.json",
        ),
        (
            &root.join("kernel/src/update.ts"),
            "/original/kernel/src/update.ts",
        ),
    ] {
        files.insert(virtual_name.into(), json!(fs::read(name).unwrap()));
    }
    let initial = files.clone();
    let mut cases = vec![];
    let mut envelopes = vec![];
    for (i, (kind, a)) in requested.iter().enumerate() {
        let before = files.clone();
        let at = if i == 5 {
            "2026-11-02T00:00:00.000Z"
        } else {
            "2026-11-01T00:00:00.000Z"
        };
        let (response, written) = native_case(&root, &fixture, kind, a, at);
        let write = written.map(|(path, text)| {
            envelopes.push(serde_json::from_str::<Value>(&text).unwrap());
            files.insert(path.clone(), json!(text.as_bytes()));
            json!({"path":path,"text":text})
        });
        cases.push(
            json!({"kind":kind,"args":a,"at":at,"before":before,"response":response,"write":write}),
        );
    }
    let mut digests = serde_json::Map::new();
    for bytes in initial.values() {
        let bytes: Vec<u8> = serde_json::from_value(bytes.clone()).unwrap();
        digests.insert(STANDARD.encode(&bytes), json!(hash(&bytes)));
        for (sha, text) in shared::inline_script_texts(&String::from_utf8_lossy(&bytes)) {
            digests.insert(STANDARD.encode(text.as_bytes()), json!(sha));
        }
    }
    let mut signatures = vec![];
    let mut verifies = vec![];
    for e in &envelopes {
        signatures.push(
            json!({"payload":e["payload"],"sig":e["sig"],"d":fixture.key_json["private"]["d"]}),
        );
        for key in [&fixture.public, &anchor] {
            let k = json!([key["kty"], key["crv"], key["x"], key["y"]]).to_string();
            verifies.push(json!({"payload":e["payload"],"sig":e["sig"],"key":k,"ok":crate::release_artifacts::verify_envelope(&e.to_string(),key).is_ok()}));
        }
    }
    let config = json!({"programs":programs,"cases":cases,"files":initial,"missing":[out,"/fixture/home-genuine.json","/fixture/z.json"],"digests":digests,"signatures":signatures,"verifies":verifies,"public":fixture.public,"nativeDescription":native_release,"homeList":home_list,"homeRelease":home_release,"key":fixture.key_json});
    let declarations = &source[source.find("const L = 'https://home.bento.page'").unwrap()
        ..source.find("ok(v(honestObs()).verdict").unwrap()];
    let body = format!(
        "{}\n{declarations}\n{section}\n{}",
        include_str!("oracle_harness_start.js"),
        include_str!("oracle_harness_end.js")
    );
    fs::write(
        stage.path.join("data.mjs"),
        format!("export default {};", config),
    )
    .unwrap();
    fs::write(stage.path.join("entry.ts"), body).unwrap();
    let bundled = bundle(
        &native.esbuild,
        &stage.path.join("entry.ts"),
        &stage.path.join("entry.bundle.mjs"),
        &stage.path,
    );
    let browser = crate::browser::Browser::launch().unwrap();
    let (result, verdict) = crate::script_tests::execute_worker_with_terminal(
        &browser,
        &stage.path,
        &bundled,
        33,
        false,
        "UTC",
        None,
    )
    .unwrap();
    assert!(verdict.is_ok(), "{result:#}\n{verdict:?}");
    eprintln!(
        "original sign-in signer/helper/worker and related rig: {} checks",
        result["results"][0]["checks"]
    );
}
