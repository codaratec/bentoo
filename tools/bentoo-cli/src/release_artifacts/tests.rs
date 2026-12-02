// SPDX-License-Identifier: MIT
use super::*;
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture {
    root: PathBuf,
    key: PathBuf,
    public: Value,
    private: Value,
    shell: PathBuf,
    pins: PathBuf,
    packs: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "bentoo-artifact-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        // Deterministic THROWAWAY key. Never reads a maintainer key or home dir.
        let signing = SigningKey::from_slice(&[7; 32]).unwrap();
        let point = signing.verifying_key().to_encoded_point(false);
        let public = json!({"kty":"EC","crv":"P-256","x":URL_SAFE_NO_PAD.encode(point.x().unwrap()),"y":URL_SAFE_NO_PAD.encode(point.y().unwrap())});
        let mut private = public.clone();
        private["d"] = json!(URL_SAFE_NO_PAD.encode([7; 32]));
        let key = root.join("ephemeral-test-key.json");
        fs::write(
            &key,
            json!({"kind":"bento-release-key","public":public,"private":private}).to_string(),
        )
        .unwrap();
        let shell = root.join("shell.html");
        fs::write(&shell, b"<!doctype html>\r\nTEST\0\xff").unwrap();
        let pins = root.join("pins.json");
        fs::write(&pins, pins_value().to_string()).unwrap();
        let packs = root.join("packs");
        fs::create_dir(&packs).unwrap();
        Self {
            root,
            key,
            public,
            private,
            shell,
            pins,
            packs,
        }
    }
    fn release(&self) -> SignReleaseOptions<'_> {
        SignReleaseOptions {
            app: "bento-type",
            version: "1.2.3",
            url: "https://example.invalid/releases/type/Bento_Type.bento.html",
            shell: &self.shell,
            key: &self.key,
            pins: Some(&self.pins),
            notes: None,
            notes_from: None,
            at: "2026-12-02T00:00:00.000Z",
        }
    }
    fn history(&self) -> SignHistoryOptions<'_> {
        SignHistoryOptions {
            app: "bento-type",
            version: "1.2.3",
            shell: &self.shell,
            pins: &self.pins,
            key: &self.key,
            held: None,
            seed: None,
            trusted_public_key: &self.public,
            at: "2026-12-02T00:00:00.000Z",
        }
    }
    fn pack_options(&self) -> SignPacksOptions<'_> {
        SignPacksOptions {
            packs_dir: &self.packs,
            key: &self.key,
            version: None,
            url_base: "packs",
            at: "2026-12-02T00:00:00.000Z",
        }
    }
    fn put_pack(&self, name: &str, language: &str) -> PathBuf {
        let path = self.packs.join(format!("{name}.pack.json"));
        fs::write(&path,json!({"app":"slides","lang":language,"label":format!("Language {language} 中文"),"version":"1.2.3","strings":{"one":"One","two":"Two"}}).to_string()).unwrap();
        path
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        assert!(self
            .root
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("bentoo-artifact-test-"));
        assert_eq!(
            self.root.parent().unwrap(),
            std::env::temp_dir().canonicalize().unwrap()
        );
        fs::remove_dir_all(&self.root).unwrap();
    }
}
fn pins_value() -> Value {
    json!({"v":1,"blocks":{"loader":"a".repeat(64),"remover":null,"bento-rt":"b".repeat(64),"bento-rt-css":"c".repeat(64)},"scriptSrc":["sha256-public-test"]})
}
fn entry(version: &str) -> Value {
    json!({"version":version,"sha256":"a".repeat(64),"at":"2026-12-02T00:00:00.000Z","pins":pins_value()})
}
fn payload(raw: &str) -> String {
    serde_json::from_str::<Value>(raw).unwrap()["payload"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn release_artifacts_exact_utf8_payload_and_p1363_envelope() {
    let f = Fixture::new();
    let before = fs::read(&f.key).unwrap();
    let text = " {\n  \"z\":\"中文 😀 <&\", \"a\":1.0\n}\n";
    let raw = sign_payload(text, &f.key).unwrap();
    let envelope: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(envelope["payload"], text);
    assert_eq!(
        STANDARD
            .decode(envelope["sig"].as_str().unwrap())
            .unwrap()
            .len(),
        64
    );
    assert!(raw.ends_with("\n"));
    assert!(raw.starts_with("{\n  \"payload\": "));
    assert_eq!(verify_envelope(&raw, &f.public).unwrap()["z"], "中文 😀 <&");
    assert_eq!(fs::read(&f.key).unwrap(), before);
    let mut changed = envelope.clone();
    changed["payload"] = json!(text.trim());
    assert!(verify_envelope(&changed.to_string(), &f.public).is_err());
    changed = envelope.clone();
    changed["sig"] = json!("YWJj");
    assert!(verify_envelope(&changed.to_string(), &f.public).is_err());
    changed = envelope;
    changed["payload"] = json!({"a":1});
    assert!(verify_envelope(&changed.to_string(), &f.public).is_err());
    // sign-payload is the exact string primitive, even when not itself JSON.
    assert_eq!(
        payload(&sign_payload("literal text\0\n", &f.key).unwrap()),
        "literal text\0\n"
    );
    assert!(verify_envelope(&sign_payload("not JSON", &f.key).unwrap(), &f.public).is_err());
    assert!(
        sign_payload(&"\"".repeat(JSON_LIMIT as usize / 2), &f.key).is_err(),
        "escaped envelope must fit its own verifier before signing"
    );
}
#[test]
fn release_artifacts_keys_are_explicit_and_self_verifying() {
    let f = Fixture::new();
    assert!(sign_payload("{}", &f.root.join("missing-key.json")).is_err());
    for change in ["curve", "coordinate", "scalar", "halves"] {
        let mut key = read_json(&f.key).unwrap();
        match change {
            "curve" => key["public"]["crv"] = json!("P-384"),
            "coordinate" => key["public"]["x"] = json!("bad"),
            "scalar" => key["private"]["d"] = json!(URL_SAFE_NO_PAD.encode([0; 32])),
            _ => key["private"]["d"] = json!(URL_SAFE_NO_PAD.encode([9; 32])),
        }
        let path = f.root.join(format!("{change}.json"));
        fs::write(&path, key.to_string()).unwrap();
        assert!(sign_payload("{}", &path).is_err(), "{change}");
    }
    let too_large = f.root.join("huge-key.json");
    fs::write(&too_large, vec![b' '; 65 * 1024]).unwrap();
    assert!(sign_payload("{}", &too_large).is_err());
    let signing = SigningKey::from_slice(&[9; 32]).unwrap();
    let point = signing.verifying_key().to_encoded_point(false);
    let other = json!({"kty":"EC","crv":"P-256","x":URL_SAFE_NO_PAD.encode(point.x().unwrap()),"y":URL_SAFE_NO_PAD.encode(point.y().unwrap())});
    assert!(verify_envelope(&sign_payload("{}", &f.key).unwrap(), &other).is_err());
}
#[test]
fn release_artifacts_json_matches_ecmascript_numbers_and_property_order() {
    let value:Value=serde_json::from_str(r#"{"10":10,"2":2,"x":1.0,"zero":-0.0,"big":9007199254740993,"small":1e-7,"large":1e21,"00":0,"4294967295":4,"nested":{"4":1,"1":2}}"#).unwrap();
    assert_eq!(
        payload_json(&value).unwrap(),
        r#"{"2":2,"10":10,"x":1,"zero":0,"big":9007199254740992,"small":1e-7,"large":1e+21,"00":0,"4294967295":4,"nested":{"1":2,"4":1}}"#
    );
    let mut deep = json!(null);
    for _ in 0..98 {
        deep = json!([deep]);
    }
    assert!(payload_json(&deep).is_err());
    assert!(payload_json(&json!("x".repeat(JSON_LIMIT as usize))).is_err());
    assert!(
        payload_json(&json!("\0".repeat(JSON_LIMIT as usize / 5))).is_err(),
        "escaped expansion is checked before allocating the escaped text"
    );
}
#[test]
fn release_artifacts_manifest_preserves_wire_contract_and_optional_fields() {
    let f = Fixture::new();
    let mut options = f.release();
    options.notes = Some("Fixed formula layout 中文");
    options.notes_from = Some(r#"{"1.2.3":["One"],"1.2.2":["Two"]}"#);
    let raw = sign_release(&options).unwrap();
    let value = verify_envelope(&raw, &f.public).unwrap();
    assert_eq!(value["app"], "bento-type");
    assert_eq!(value["version"], "1.2.3");
    assert_eq!(value["url"], options.url);
    assert_eq!(value["sha256"], sha(&fs::read(&f.shell).unwrap()));
    assert_eq!(value["pins"], pins_value());
    let expected=format!("{{\"app\":\"bento-type\",\"version\":\"1.2.3\",\"sha256\":\"{}\",\"url\":\"{}\",\"notes\":\"Fixed formula layout 中文\",\"notesFrom\":{{\"1.2.3\":[\"One\"],\"1.2.2\":[\"Two\"]}},\"pins\":{},\"at\":\"2026-12-02T00:00:00.000Z\"}}",value["sha256"].as_str().unwrap(),options.url,payload_json(&pins_value()).unwrap());
    assert_eq!(payload(&raw), expected);
    options.notes = Some("");
    options.notes_from = Some("null");
    options.pins = None;
    let value = verify_envelope(&sign_release(&options).unwrap(), &f.public).unwrap();
    assert!(
        value.get("notes").is_none()
            && value.get("notesFrom").is_none()
            && value.get("pins").is_none()
    );
    options.notes_from = Some("[]");
    assert_eq!(
        verify_envelope(&sign_release(&options).unwrap(), &f.public).unwrap()["notesFrom"],
        json!([])
    );
    options.notes_from = Some("broken");
    assert!(sign_release(&options).is_err());
    options.notes_from = None;
    options.pins = Some(&f.pins);
    fs::write(&f.pins, r#"{"v":2,"blocks":{"loader":"x"},"scriptSrc":[]}"#).unwrap();
    assert!(sign_release(&options).is_err());
}
#[test]
fn release_artifacts_history_only_grows_with_exact_held_entries() {
    let e1 = entry("1.0.0");
    let mut e2 = entry("1.1.0");
    e2["unmodeled"] = json!({"signed":"must remain"});
    let h1 = next_history("bento-test", None, &e1).unwrap();
    let h2 = next_history("bento-test", Some(&h1), &e2).unwrap();
    assert_eq!(h2["releases"], json!([e2, e1]));
    assert_eq!(next_history("bento-test", Some(&h2), &e2).unwrap(), h2);
    let mut altered = e2.clone();
    altered["at"] = json!("different date");
    assert!(next_history("bento-test", Some(&h2), &altered).is_err());
    altered = e2.clone();
    altered["sha256"] = json!("b".repeat(64));
    assert!(next_history("bento-test", Some(&h2), &altered).is_err());
    assert!(next_history("bento-test", Some(&h2), &entry("1.0.5")).is_err());
    assert!(next_history("bento-other", Some(&h2), &entry("2.0.0")).is_err());
    for releases in [json!([e1, e2]), json!([e2, e2]), json!([{"version":"bad"}])] {
        assert!(validate_history(&json!({"app":"bento-test","v":1,"releases":releases})).is_err());
    }
    assert!(validate_history(&json!({"app":"bento-test","v":1,"releases":[]})).is_ok());
    let big = next_history("bento-test", None, &entry("9007199254740992.0.0")).unwrap();
    assert!(
        next_history("bento-test", Some(&big), &entry("9007199254740993.0.0")).is_err(),
        "frozen JS Number rounds adjacent large components to equality"
    );
}
#[test]
fn release_artifacts_history_signing_verifies_held_and_sorts_first_seed() {
    let f = Fixture::new();
    let mut options = f.history();
    let first = sign_history(&options).unwrap();
    let invalid_trust = json!({"kty":"EC","crv":"P-384"});
    options.trusted_public_key = &invalid_trust;
    assert!(
        sign_history(&options).is_err(),
        "a new history must verify with its explicit trust root too"
    );
    options.trusted_public_key = &f.public;
    let held = f.root.join("held.json");
    fs::write(&held, &first).unwrap();
    options.held = Some(&held);
    options.version = "1.3.0";
    let second = verify_envelope(&sign_history(&options).unwrap(), &f.public).unwrap();
    assert_eq!(second["releases"][0]["version"], "1.3.0");
    assert_eq!(
        second["releases"][1],
        verify_envelope(&first, &f.public).unwrap()["releases"][0]
    );
    let mut wrong: Value = serde_json::from_str(&first).unwrap();
    wrong["payload"] = json!("{}");
    fs::write(&held, wrong.to_string()).unwrap();
    assert!(sign_history(&options).is_err());
    let seed = f.root.join("seed.json");
    fs::write(&seed, json!([entry("1.0.0"), entry("1.2.0")]).to_string()).unwrap();
    options.held = None;
    options.seed = Some(&seed);
    let seeded = verify_envelope(&sign_history(&options).unwrap(), &f.public).unwrap();
    assert_eq!(
        seeded["releases"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["version"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["1.3.0", "1.2.0", "1.0.0"]
    );
    fs::write(&seed, json!([entry("1.0.0"), entry("1.0.0")]).to_string()).unwrap();
    assert!(sign_history(&options).is_err());
}
#[test]
fn release_artifacts_pack_index_is_complete_and_each_hash_pins_original_bytes() {
    let f = Fixture::new();
    let fr = f.put_pack("b", "fr");
    f.put_pack("a", "en");
    let options = f.pack_options();
    let before = fs::read(&fr).unwrap();
    let listings = list_packs(&f.packs, "https://example.invalid/packs/").unwrap();
    assert_eq!(listings[0]["lang"], "en");
    assert_eq!(listings[0]["strings"], 2);
    assert_eq!(listings[1]["sha256"], sha(&before));
    assert_eq!(listings[1]["bytes"], before.len());
    let index = f.root.join("packs.json");
    let raw = sign_packs(&options).unwrap().unwrap();
    fs::write(&index, &raw).unwrap();
    let signed = gate_pack_index(&index, &f.packs, &f.public).unwrap();
    assert_eq!(signed["app"], "bento-slides");
    assert_eq!(signed["version"], "1.2.3");
    assert!(signed["packs"][0].get("strings").is_none());
    assert_eq!(signed["packs"][0]["url"], "packs/a.pack.json");
    assert_eq!(fs::read(&fr).unwrap(), before);
    fs::write(&fr, b"{}").unwrap();
    assert!(gate_pack_index(&index, &f.packs, &f.public).is_err());
    fs::write(&fr, &before).unwrap();
    let extra = f.put_pack("orphan", "ja");
    assert!(gate_pack_index(&index, &f.packs, &f.public).is_err());
    fs::remove_file(extra).unwrap();
    fs::remove_file(fr).unwrap();
    assert!(gate_pack_index(&index, &f.packs, &f.public).is_err());
}
#[test]
fn release_artifacts_empty_missing_duplicate_and_bad_pack_controls() {
    let f = Fixture::new();
    let missing = f.root.join("absent");
    let mut options = f.pack_options();
    options.key = Path::new("a-key-that-does-not-exist");
    assert!(sign_packs(&options).unwrap().is_none());
    options.packs_dir = &missing;
    assert!(sign_packs(&options).unwrap().is_none());
    let first = f.put_pack("first", "en");
    let second = f.put_pack("second", "en");
    assert!(list_packs(&f.packs, "packs").is_err());
    fs::remove_file(second).unwrap();
    for value in [
        json!({"lang":"en","label":"English","app":"type","strings":{}}),
        json!({"lang":"en","strings":{}}),
        json!({"lang":"en","label":"English","strings":null}),
        json!({"lang":"../en","label":"English","strings":{}}),
    ] {
        fs::write(&first, value.to_string()).unwrap();
        assert!(list_packs(&f.packs, "packs").is_err());
    }
    fs::write(&first, "not JSON").unwrap();
    assert!(list_packs(&f.packs, "packs").is_err());
}
#[test]
fn release_artifacts_pack_gate_refuses_wrong_app_signature_and_path_aliases() {
    let f = Fixture::new();
    f.put_pack("first", "en");
    let raw = sign_packs(&f.pack_options()).unwrap().unwrap();
    let index = f.root.join("index.json");
    let good = verify_envelope(&raw, &f.public).unwrap();
    for kind in ["app", "path", "duplicate", "hash"] {
        let mut value = good.clone();
        match kind {
            "app" => value["app"] = json!("bento-type"),
            "path" => value["packs"][0]["url"] = json!("../%2ffirst.pack.json"),
            "duplicate" => {
                let v = value["packs"][0].clone();
                value["packs"].as_array_mut().unwrap().push(v);
            }
            _ => value["packs"][0]["sha256"] = json!("f".repeat(64)),
        }
        fs::write(
            &index,
            sign_payload(&payload_json(&value).unwrap(), &f.key).unwrap(),
        )
        .unwrap();
        assert!(
            gate_pack_index(&index, &f.packs, &f.public).is_err(),
            "{kind}"
        );
    }
    let mut bad: Value = serde_json::from_str(&raw).unwrap();
    bad["sig"] = json!("bad");
    fs::write(&index, bad.to_string()).unwrap();
    assert!(gate_pack_index(&index, &f.packs, &f.public).is_err());
}
#[test]
fn release_artifacts_updater_public_key_reader_never_searches_private_locations() {
    let f = Fixture::new();
    fs::create_dir(f.root.join("kernel")).unwrap();
    fs::create_dir(f.root.join("kernel/src")).unwrap();
    let src = format!(
        "const PUBLIC_KEY_JWK = {{ kty: 'EC', crv: 'P-256', x: '{}', y: '{}' }} as const",
        f.public["x"].as_str().unwrap(),
        f.public["y"].as_str().unwrap()
    );
    fs::write(f.root.join("kernel/src/update.ts"), src).unwrap();
    assert_eq!(release_public_key(&f.root).unwrap(), f.public);
    fs::write(f.root.join("kernel/src/update.ts"), "no public key").unwrap();
    assert!(release_public_key(&f.root).is_err());
}

#[test]
#[ignore = "requires Chrome; run this focused native CDP/WebCrypto test explicitly"]
fn release_artifacts_browser_webcrypto_cross_verifies_both_directions() {
    let f = Fixture::new();
    let literal = " {\n\"order\":2,\"text\":\"中文 😀\",\"float\":1.0}\n";
    let signed = sign_payload(literal, &f.key).unwrap();
    let browser = crate::browser::Browser::launch().unwrap();
    let mut page = browser.page().unwrap();
    page.command("Runtime.enable", json!({})).unwrap();
    page.command("Network.enable", json!({})).unwrap();
    page.command(
        "Network.setBlockedURLs",
        json!({"urls":["http://*","https://*"]}),
    )
    .unwrap();
    let html = f.root.join("webcrypto.html");
    fs::write(
        &html,
        "<!doctype html><meta charset=utf-8><title>native signing test</title>",
    )
    .unwrap();
    let url = reqwest::Url::from_file_path(&html).unwrap();
    page.command("Page.navigate", json!({"url":url.as_str()}))
        .unwrap();
    page.wait("!!globalThis.crypto?.subtle").unwrap();
    let expression=format!(r#"(async()=>{{const raw={raw},pub={public},priv={private},e=JSON.parse(raw),decode=s=>Uint8Array.from(atob(s),c=>c.charCodeAt(0)),enc=new TextEncoder();const key=await crypto.subtle.importKey('jwk',pub,{{name:'ECDSA',namedCurve:'P-256'}},false,['verify']);const verify=async p=>crypto.subtle.verify({{name:'ECDSA',hash:'SHA-256'}},key,decode(e.sig),enc.encode(p));const privateKey=await crypto.subtle.importKey('jwk',priv,{{name:'ECDSA',namedCurve:'P-256'}},false,['sign']);const text='{{"browser":"中文", "n":1.0}}\n';const sig=await crypto.subtle.sign({{name:'ECDSA',hash:'SHA-256'}},privateKey,enc.encode(text));let s='';for(const b of new Uint8Array(sig))s+=String.fromCharCode(b);const jsonInput={input};return {{good:await verify(e.payload),tampered:await verify(e.payload+' '),signatureBytes:decode(e.sig).length,envelope:JSON.stringify({{payload:text,sig:btoa(s)}}),json:JSON.stringify(JSON.parse(jsonInput)),langs:['zh-CN','fr','pt-BR','pt','en','de','zh-Hant','ar','en-GB','es-419'].sort((a,b)=>a.localeCompare(b))}}}})()"#,
        raw=serde_json::to_string(&signed).unwrap(),public=f.public,private=f.private,input=serde_json::to_string(r#"{"10":10,"2":2,"x":1.0,"zero":-0.0,"big":9007199254740993,"small":1e-7,"large":1e21}"#).unwrap());
    let actual = page.evaluate(&expression).unwrap();
    assert_eq!(actual["good"], true);
    assert_eq!(actual["tampered"], false);
    assert_eq!(actual["signatureBytes"], 64);
    assert_eq!(
        verify_envelope(actual["envelope"].as_str().unwrap(), &f.public).unwrap()["browser"],
        "中文"
    );
    let value: Value = serde_json::from_str(
        r#"{"10":10,"2":2,"x":1.0,"zero":-0.0,"big":9007199254740993,"small":1e-7,"large":1e21}"#,
    )
    .unwrap();
    assert_eq!(actual["json"], payload_json(&value).unwrap());
    let mut langs = vec![
        "zh-CN", "fr", "pt-BR", "pt", "en", "de", "zh-Hant", "ar", "en-GB", "es-419",
    ];
    langs.sort_by_key(|s| s.to_ascii_lowercase());
    assert_eq!(actual["langs"], json!(langs));
    // Independent browser-created signature, not a second invocation of Rust.
    let bad: Signature = SigningKey::from_slice(&[9; 32])
        .unwrap()
        .sign(literal.as_bytes());
    let envelope = json!({"payload":literal,"sig":STANDARD.encode(bad.to_bytes())});
    assert!(verify_envelope(&envelope.to_string(), &f.public).is_err());
    page.command("Page.close", json!({})).unwrap();
}
