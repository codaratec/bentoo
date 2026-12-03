// SPDX-License-Identifier: MIT
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use p256::{
    ecdsa::{signature::Signer, Signature, SigningKey},
    elliptic_curve::rand_core::OsRng,
};
use std::{fs, process::Command};
fn pin(root: &Path, file: &str, expected: &str) -> String {
    let s = String::from_utf8(
        read_verified_file(&root.join(file), 512 * 1024)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(sha(s.replace("\r\n", "\n")), expected);
    s
}
pub(super) fn fixture_key() -> (SigningKey, Value, Value) {
    let key = SigningKey::random(&mut OsRng);
    let p = key.verifying_key().to_encoded_point(false);
    let public = json!({"kty":"EC","crv":"P-256","x":base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(p.x().unwrap()),"y":base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(p.y().unwrap())});
    let mut private = public.clone();
    private["d"] = json!(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(key.to_bytes()));
    (key, public, private)
}
pub(super) const SHELL: &str = concat!(
    "<!doctype html><title>shell</title><script id=\"bento-doc\" type=\"application/json\">{}</scr",
    "ipt>"
);
pub(super) fn signed(key: &SigningKey, payload: &Value) -> String {
    let payload = crate::release_artifacts::payload_json(payload).unwrap();
    let sig: Signature = key.sign(payload.as_bytes());
    serde_json::to_string_pretty(&json!({"payload":payload,"sig":STANDARD.encode(sig.to_bytes())}))
        .unwrap()
}
pub(super) fn fixture_files(key: &SigningKey) -> BTreeMap<String, Vec<u8>> {
    let pack = r#"{"lang":"xx","strings":{}}"#;
    let m = json!({"app":"bento-slides","version":"1.0.0","sha256":sha(SHELL),"url":"https://bento.page/releases/slides/Bento_Slides.bento.html"});
    let ps = json!({"app":"bento-slides","version":"1.0.0","packs":[{"lang":"xx","url":"packs/bento-slides-1.0.0-xx.pack.json","sha256":sha(pack)}]});
    let mut files = BTreeMap::new();
    for (p, s) in [
        ("index.html", "<!doctype html><title>landing</title>"),
        ("404.html", "<!doctype html><title>not found</title>"),
        ("hello.bento.html", SHELL),
        ("help/index.html", "<!doctype html><title>help</title>"),
        ("CNAME", "bento.page\n"),
        (".nojekyll", ""),
        ("_headers", "/*\n  Access-Control-Allow-Origin: *\n"),
        ("releases/slides/Bento_Slides.bento.html", SHELL),
        (
            "releases/slides/packs/bento-slides-1.0.0-xx.pack.json",
            pack,
        ),
        ("releases/tray/manifest.json", r#"{"version":"1.0.0"}"#),
    ] {
        files.insert(p.into(), s.as_bytes().to_vec());
    }
    files.insert("og.png".into(), vec![0x89, 0x50, 0x4e, 0x47, 1, 2, 3]);
    files.insert(
        "releases/slides/manifest.json".into(),
        signed(key, &m).into_bytes(),
    );
    files.insert(
        "releases/slides/packs.json".into(),
        signed(key, &ps).into_bytes(),
    );
    files
}
pub(super) fn run_original(root: &Path) -> Value {
    let original = pin(root, SOURCE, SOURCE_PIN);
    let rig = pin(
        root,
        "scripts/test-verify-site.mjs",
        "499bc4480c9ff4041e4fdd81f20ac7d5bc115e3c5ced426adf5f1a95254d33e5",
    );
    let native = crate::deps::verify_installed(root).unwrap();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    for d in ["host", "rig", "original"] {
        fs::create_dir(stage.path.join(d)).unwrap();
    }
    let (key, public, private) = fixture_key();
    let files = fixture_files(&key);
    let mut digests = BTreeMap::new();
    for b in files.values() {
        digests.insert(STANDARD.encode(b), sha(b));
    }
    for b in [format!("{SHELL} ").into_bytes(), b"moved".to_vec()] {
        digests.insert(STANDARD.encode(&b), sha(&b));
    }
    let manifest = text(&files["releases/slides/manifest.json"]);
    let mut tampered: Value = serde_json::from_str(&manifest).unwrap();
    tampered["payload"] = json!(tampered["payload"]
        .as_str()
        .unwrap()
        .replace("1.0.0", "9.9.9"));
    let tampered = serde_json::to_string(&tampered).unwrap();
    digests.insert(
        STANDARD.encode(tampered.as_bytes()),
        sha(tampered.as_bytes()),
    );
    let mut signatures = BTreeMap::new();
    for name in [
        "releases/slides/manifest.json",
        "releases/slides/packs.json",
    ] {
        let e: Value = serde_json::from_slice(&files[name]).unwrap();
        let bytes = STANDARD.decode(e["sig"].as_str().unwrap()).unwrap();
        signatures.insert(e["payload"].as_str().unwrap().to_string(), bytes);
    }
    let updater = text(
        &read_verified_file(&root.join("kernel/src/update.ts"), 4 * 1024 * 1024)
            .unwrap()
            .unwrap(),
    );
    fs::write(stage.path.join("host/input.json"),serde_json::to_vec(&json!({"public":public,"private":private,"digests":digests,"signatures":signatures,"updater":updater})).unwrap()).unwrap();
    fs::write(stage.path.join("host/io.js"), include_str!("oracle_io.js")).unwrap();
    fs::write(stage.path.join("original/verify-site.mjs"), original).unwrap();
    fs::write(stage.path.join("rig/test-verify-site.mjs"), rig).unwrap();
    fs::write(
        stage.path.join("rig/verify-site.mjs"),
        include_str!("oracle_wrapper.js"),
    )
    .unwrap();
    fs::write(stage.path.join("entry.mjs"),"import{exitToken,report}from'./host/io.js';try{await import('./rig/test-verify-site.mjs')}catch(e){if(e!==exitToken)throw e}export const result=report();").unwrap();
    let bin = stage.path.join(if cfg!(windows) {
        "esbuild.exe"
    } else {
        "esbuild"
    });
    let bytes = read_verified_file(&native.esbuild, 64 * 1024 * 1024)
        .unwrap()
        .unwrap();
    assert_eq!(sha(&bytes), native.esbuild_sha256);
    fs::write(&bin, bytes).unwrap();
    fs::set_permissions(&bin, fs::metadata(&native.esbuild).unwrap().permissions()).unwrap();
    let mut cmd = Command::new(bin);
    cmd.arg(stage.path.join("entry.mjs"))
        .args([
            "--bundle",
            "--format=esm",
            "--platform=browser",
            "--target=es2022",
            "--log-level=error",
            "--define:import.meta.url=\"file:///repo/scripts/verify-site.mjs\"",
        ])
        .arg(format!("--outfile={}", stage.path.join("out.js").display()));
    for n in ["fs", "path", "os", "crypto", "http", "url"] {
        cmd.arg(format!(
            "--alias:node:{n}={}",
            stage.path.join("host/io.js").display()
        ));
    }
    let output = cmd.output().unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    let bundle = fs::read_to_string(stage.path.join("out.js")).unwrap();
    let browser =
        crate::browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = driver(&browser, &stage.path).unwrap();
    let result=crate::home_web_build::bounded_worker(&mut page,&format!("try{{const m=await import(URL.createObjectURL(new Blob([{}],{{type:'text/javascript'}})));__homeSend({{ok:true,denied:[],result:m.result}})}}catch(e){{__homeSend({{ok:false,denied:[],error:String(e.stack??e)}})}}",json!(bundle))).unwrap();
    assert_eq!(result["ok"], true, "{result}");
    let r = result["result"].clone();
    assert_eq!(r["exitCode"], 0, "{r}");
    assert_eq!(r["denied"], json!([]));
    assert!(
        r["logs"].as_array().unwrap().iter().any(|s| s
            .as_str()
            .is_some_and(|s| s.trim() == "27/27 checks passed")),
        "{r}"
    );
    r
}
#[test]
#[ignore = "requires native Chrome and locked Go compiler; complete original verification rig and Rust differential"]
fn complete_original_rig_and_all_captured_native_verifications() {
    let root = crate::default_root().unwrap();
    let source = run_original(&root);
    assert!(!source["plans"].as_array().unwrap().is_empty());
    for vector in source["plans"].as_array().unwrap() {
        let files: Vec<String> = serde_json::from_value(vector["files"].clone()).unwrap();
        let actual = url_plan(&files);
        let expected: Vec<algorithms::Plan> =
            serde_json::from_value(vector["result"].clone()).unwrap();
        assert_eq!(actual, expected);
    }
    assert!(!source["anchors"].as_array().unwrap().is_empty());
    for vector in source["anchors"].as_array().unwrap() {
        let updater = vector["src"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| fs::read_to_string(root.join("kernel/src/update.ts")).unwrap());
        assert_eq!(release_jwk(&updater).unwrap(), vector["result"]);
    }
    let vectors = source["cases"].as_array().unwrap();
    assert!(vectors.len() >= 10);
    for vector in vectors {
        let stage =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let tree = stage.path.join("tree");
        fs::create_dir(&tree).unwrap();
        for (name, body) in vector["files"].as_object().unwrap() {
            let p = tree.join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            let bytes: Vec<u8> = serde_json::from_value(body.clone()).unwrap();
            fs::write(p, bytes).unwrap();
        }
        let fetcher = super::tests::RecordedFetcher::from_value(&vector["network"]);
        let options = Options {
            tree,
            base: vector["base"].as_str().unwrap().into(),
            candidate: vector["candidate"].as_str().map(String::from),
            preview: vector["preview"].as_bool().unwrap(),
            allow: serde_json::from_value(vector["allow"].clone()).unwrap(),
            concurrency: 8,
            public_key: Some(vector["jwk"].clone()),
        };
        let got = verify_with(&root, &options, &fetcher).unwrap();
        assert_eq!(
            json!({"failures":got.failures,"accepted":got.accepted,"expected":got.expected,"notes":got.notes,"checked":got.checked}),
            vector["result"],
            "scenario base={} candidate={} preview={}",
            vector["base"],
            vector["candidate"],
            vector["preview"]
        );
    }
    for c in source["comparisons"].as_array().unwrap() {
        let a = serde_json::from_value(c["a"].clone()).unwrap();
        let b = serde_json::from_value(c["b"].clone()).unwrap();
        let o = &c["options"];
        assert_eq!(
            serde_json::to_value(compare_responses(
                &a,
                &b,
                o["aOrigin"].as_str().unwrap(),
                o["bOrigin"].as_str().unwrap(),
                o["preview"].as_bool().unwrap()
            ))
            .unwrap(),
            c["result"]
        );
    }
    println!(
        "complete original verify-site rig and {} native scenarios passed",
        vectors.len()
    );
}
