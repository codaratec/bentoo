// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
#[allow(dead_code)]
#[path = "../src/shell_gate.rs"]
mod shell_gate;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use shell_gate::*;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
const CLOSE: &str = concat!("</scr", "ipt>");
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const RT: &str = "function serialize(){return '[data-bento-transient]'}";
const CSS: &str = "body{color:#123456;background:#abcdef}";
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn source() -> String {
    fs::read_to_string(root().join("kernel/src/save.ts")).unwrap()
}
fn plain(doc: &str) -> String {
    format!("<!doctype html><html><head>{OPEN}{doc}{CLOSE}</head><body><div id=\"app\"></div><script>void 'plain runtime';{CLOSE}</body></html>")
}
fn encode86(bytes: &[u8]) -> String {
    let alphabet = (b'!'..=b'~')
        .filter(|b| !b"<>&\"'\\-{ ".contains(b))
        .collect::<Vec<_>>();
    let mut text = String::new();
    for chunk in bytes.chunks(4) {
        let mut value = 0u64;
        for at in 0..4 {
            value = value * 256 + u64::from(chunk.get(at).copied().unwrap_or(0));
        }
        let mut digits = [0u8; 5];
        for at in (0..5).rev() {
            digits[at] = alphabet[(value % 86) as usize];
            value /= 86;
        }
        for byte in digits
            .iter()
            .take(if chunk.len() == 4 { 5 } else { chunk.len() + 1 })
        {
            text.push(*byte as char);
        }
    }
    text
}
fn encode91(bytes: &[u8]) -> String {
    let alphabet = (b'!'..=b'~')
        .filter(|b| !b"<>{".contains(b))
        .collect::<Vec<_>>();
    let (mut acc, mut bits) = (0u32, 0u32);
    let mut out = String::new();
    for byte in bytes {
        acc = acc * 256 + u32::from(*byte);
        bits += 8;
        while bits >= 13 {
            bits -= 13;
            let value = acc >> bits;
            acc -= value << bits;
            out.push(alphabet[(value / 91) as usize] as char);
            out.push(alphabet[(value % 91) as usize] as char);
        }
    }
    if bits > 6 {
        let value = acc << (13 - bits);
        out.push(alphabet[(value / 91) as usize] as char);
        out.push(alphabet[(value % 91) as usize] as char);
    } else if bits > 0 {
        out.push(alphabet[(acc << (6 - bits)) as usize] as char);
    }
    out
}
// Literal-only range encoder, independent of the production LZMA reader.
fn raw_lzma(text: &[u8]) -> Vec<u8> {
    struct Encoder {
        low: u64,
        range: u32,
        cache: u8,
        pending: usize,
        out: Vec<u8>,
        p: Vec<u32>,
    }
    impl Encoder {
        fn shift(&mut self) {
            if (self.low as u32) < 0xff000000 || self.low >> 32 != 0 {
                let mut value = self.cache;
                loop {
                    self.out.push(value.wrapping_add((self.low >> 32) as u8));
                    value = 255;
                    self.pending -= 1;
                    if self.pending == 0 {
                        break;
                    }
                }
                self.cache = ((self.low as u32) >> 24) as u8;
            }
            self.pending += 1;
            self.low = ((self.low as u32) << 8) as u64;
        }
        fn bit(&mut self, index: usize, bit: u32) {
            let bound = (self.range >> 11) * self.p[index];
            if bit == 0 {
                self.range = bound;
                self.p[index] += (2048 - self.p[index]) >> 5;
            } else {
                self.low += u64::from(bound);
                self.range -= bound;
                self.p[index] -= self.p[index] >> 5;
            }
            if self.range < 0x1000000 {
                self.range <<= 8;
                self.shift();
            }
        }
    }
    let mut encoder = Encoder {
        low: 0,
        range: u32::MAX,
        cache: 0,
        pending: 1,
        out: vec![],
        p: vec![1024; 8004],
    };
    let mut previous = 0;
    for byte in text {
        encoder.bit(0, 0);
        let base = 1860 + 768 * (previous >> 5) as usize;
        let mut node = 1;
        for shift in (0..8).rev() {
            let bit = u32::from((byte >> shift) & 1);
            encoder.bit(base + node, bit);
            node = (node << 1) | bit as usize;
        }
        previous = *byte;
    }
    for _ in 0..5 {
        encoder.shift();
    }
    let mut out = (text.len() as u32).to_le_bytes().to_vec();
    out.extend(encoder.out);
    out
}
fn carrier(kind: &str, bytes: &[u8]) -> String {
    let compressed = miniz_oxide::deflate::compress_to_vec(bytes, 9);
    match kind {
        "bento/deflate-b64" => STANDARD.encode(compressed),
        "bento/deflate-b86" => encode86(&compressed),
        "bento/lzma-b91" => encode91(&raw_lzma(bytes)),
        _ => panic!("test carrier"),
    }
}
fn packed(kind: &str, runtime: &[u8], css: Option<&[u8]>) -> String {
    let mut payload = format!(
        "<script type=\"{kind}\" id=\"bento-rt\">{}{CLOSE}",
        carrier(kind, runtime)
    );
    if let Some(css) = css {
        payload.push_str(&format!(
            "<script type=\"{kind}\" id=\"bento-rt-css\">{}{CLOSE}",
            carrier(kind, css)
        ));
    }
    format!("<!doctype html><html><head>{OPEN}{CLOSE}{payload}</head><body><div id=\"app\"></div><script>void 'bento-rt-css';node.setAttribute('data-bento-transient','1');{CLOSE}</body></html>")
}
struct Fixture {
    parent: PathBuf,
    path: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        // The clock moves in 100 ns steps: tests started together can read the
        // same nanosecond and would name one directory. Each fixture takes a
        // number of its own as well, so `create_dir` never meets its twin.
        static NUMBERS: AtomicU64 = AtomicU64::new(0);
        let path = parent.join(format!(
            "bentoo-legacy-gate-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NUMBERS.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self { parent, path }
    }
    fn authorities(&self) {
        for (path, _) in AUTHORITIES {
            let target = self.path.join(path);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::copy(root().join(path), target).unwrap();
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if self.path.parent() == Some(&self.parent)
            && self
                .path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("bentoo-legacy-gate-")
        {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

#[test]
fn legacy_uncompressed_defaults_and_every_app_format_remain_accepted() {
    let source = source();
    let empty = check_html(&plain(""), Some(&source)).unwrap();
    assert!(!empty.compressed && empty.source_checks_run);
    assert_eq!(empty.success_message(),"conformance gate: old-updater splice contract OK (incl. pack- and preview-carrying shells); no test-seal hook");
    for app in [
        "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail",
    ] {
        check_html(
            &plain(
                &json!({"format":format!("bento/{app}"),"docId":"never-regenerated"}).to_string(),
            ),
            None,
        )
        .unwrap();
    }
    for text in [
        "null",
        "1e400",
        r#""\ud800""#,
        r#"{"duplicate":1,"duplicate":2}"#,
        "\u{feff}{}\u{2028}",
    ] {
        check_html(&plain(text), None).unwrap();
    }
    let deep = format!("{}0{}", "[".repeat(3000), "]".repeat(3000));
    check_html(&plain(&deep), None).unwrap();
}
#[test]
fn all_three_permanent_carriers_and_original_optional_payload_shape_pass() {
    for kind in ["bento/deflate-b64", "bento/deflate-b86", "bento/lzma-b91"] {
        let shell = packed(kind, RT.as_bytes(), Some(CSS.as_bytes()));
        assert!(
            check_html(&shell, Some(&source())).unwrap().compressed,
            "{kind}"
        );
        let one = packed(kind, RT.as_bytes(), None);
        assert!(check_html(&one, None).unwrap().compressed);
    }
    let unknown = plain("{}").replace(
        "</head>",
        &format!(
            "<script type=\"bento/future\">ignored by the original payload list{CLOSE}</head>"
        ),
    );
    assert!(!check_html(&unknown, None).unwrap().compressed);
}

#[test]
fn file_utf8_replacement_and_raw_lzma_ignored_prefix_preserve_legacy_readers() {
    let fixture = Fixture::new();
    fixture.authorities();
    let path = fixture.path.join("replacement.html");
    let mut bytes = plain("{}").into_bytes();
    bytes.extend_from_slice(&[0xff]);
    fs::write(&path, bytes).unwrap();
    gate_file(&fixture.path, &path).unwrap();
    check_html(&ignored_lzma_prefix_shell(), None).unwrap();
}

fn ignored_lzma_prefix_shell() -> String {
    let mut raw = raw_lzma(RT.as_bytes());
    raw[4] = 255;
    packed("bento/lzma-b91", RT.as_bytes(), None)
        .replace(&carrier("bento/lzma-b91", RT.as_bytes()), &encode91(&raw))
}
fn hostile_cases() -> Vec<(String, String)> {
    let good = packed("bento/deflate-b64", RT.as_bytes(), Some(CSS.as_bytes()));
    let mut cases=vec![("no-doc".into(),good.replace(OPEN,"<script id=\"wrong\">")),("uppercase-doc-close".into(),good.replacen(CLOSE,&CLOSE.to_uppercase(),1)),("unescaped-data".into(),good.replacen(OPEN,&format!("{OPEN}{{\"x\":\"<tag>\"}}"),1)),("invalid-json".into(),good.replacen(OPEN,&format!("{OPEN}{{]"),1)),("duplicate-doc".into(),good.replace("</head>",&format!("{OPEN}{{}}{CLOSE}</head>"))),("duplicate-lang".into(),good.replace("</head>",&format!("<script type=\"application/bento+lang\" id=\"x\">{{}}{CLOSE}<script type=\"application/bento+lang\" id=\"x\">{{}}{CLOSE}</head>"))),("raw-seal".into(),good.replace("</head>","<!-- __bentoTestSeal --></head>")),("loader-mention-only".into(),good.replace("setAttribute('data-bento-transient'","getAttribute('data-bento-transient'")),("loader-missing".into(),good.replace("void 'bento-rt-css';","void 'unrelated';")),("plaintext-css".into(),good.replace("</head>",&format!("<style>{CSS}</style></head>"))),("plaintext-runtime".into(),good.replace("</head>",&format!("<script>{RT}{CLOSE}</head>"))),("no-head-insertion".into(),good.replace("</head>","</HEAD>")),("no-preview-insertion".into(),good.replace("</body>","</BODY>")),("empty-css".into(),packed("bento/deflate-b64",RT.as_bytes(),Some(b""))),("runtime-marker-missing".into(),packed("bento/deflate-b64",b"var other='nonempty'",Some(CSS.as_bytes()))),("compressed-seal".into(),packed("bento/deflate-b64",format!("{RT};window.__bentoTestSeal={{}};").as_bytes(),Some(CSS.as_bytes())))];
    for forbidden in [concat!("</scr", "ipt"), "<!--", "-->", "]]>", "${"] {
        cases.push((
            format!("forbidden-{forbidden}"),
            good.replacen(
                "id=\"bento-rt\">",
                &format!("id=\"bento-rt\">{forbidden}"),
                1,
            ),
        ));
    }
    for text in [
        "NaN",
        "{\"x\":1,}",
        "\u{0085}{}",
        "[1,,2]",
        "\"raw\nnewline\"",
    ] {
        cases.push((format!("json-{text}"), plain(text)));
    }
    for kind in ["bento/deflate-b64", "bento/deflate-b86", "bento/lzma-b91"] {
        cases.push((
            format!("bad-carrier-{kind}"),
            packed(kind, RT.as_bytes(), Some(CSS.as_bytes())).replacen(
                "id=\"bento-rt\">",
                "id=\"bento-rt\">!",
                1,
            ),
        ));
    }
    cases
}
#[test]
fn independent_hostile_controls_fail_without_poisoning_subsequent_passes() {
    let source = source();
    let good = plain("{}");
    for (name, html) in hostile_cases() {
        if name == "bad-carrier-bento/deflate-b64" {
            continue;
        }
        let error = check_html(&html, Some(&source)).expect_err(&name);
        assert_eq!(error.exit_code, 1);
        assert!(error.message.starts_with("GATE:"));
        check_html(&good, Some(&source)).unwrap();
    }
}
#[test]
fn scanner_preserves_ascii_case_boundaries_and_ecmascript_whitespace() {
    for extra in [
        "<SCRIPT type=\"application/bento+lang\" id=\"extra\">{}</SCRIPT\u{00a0}>".to_owned(),
        "<script中>not data</SCRIPT>".to_owned(),
        "<ſcript>not a script</SCRIPT>".to_owned(),
        format!("<script type=\"application/bento+lang\" id='bento-doc'>{{}}{CLOSE}"),
    ] {
        check_html(
            &plain("{}").replace("</head>", &format!("{extra}</head>")),
            None,
        )
        .unwrap();
    }
    let source = source().replace(
        "previewAllowed(body)",
        "previewAllowed\u{feff}(\u{feff}body\u{feff})",
    );
    check_html(&plain("{}"), Some(&source)).unwrap();
}
#[test]
fn every_mutable_save_guard_is_required_but_vendored_kernel_absence_is_allowed() {
    let source = source();
    check_source_contract(Some(&source)).unwrap();
    check_source_contract(None).unwrap();
    for value in [
        "replace(/</g, '\\\\u003c')",
        "previewAllowed(body)",
        "parseEnvelope(body) === null",
        "!encrypted",
        "previewIsSafe(host.innerHTML)",
        "PREVIEW_REMOVER",
        "removeChild",
        "insertBefore(remover, host.nextSibling)",
    ] {
        assert!(source.contains(value), "{value}");
        let changed = source.replace(value, "REMOVED_NATIVE_GATE_GUARD");
        assert!(check_html(&plain("{}"), Some(&changed)).is_err(), "{value}");
    }
}
#[test]
fn full_original_authority_drift_fails_closed_and_save_source_remains_mutable() {
    let fixture = Fixture::new();
    fixture.authorities();
    check_authorities(&fixture.path).unwrap();
    let shell = fixture.path.join("shell.html");
    fs::write(&shell, plain("{}")).unwrap();
    assert!(!gate_file(&fixture.path, &shell).unwrap().source_checks_run);
    for (path, _) in AUTHORITIES {
        let path = fixture.path.join(path);
        let original = fs::read(&path).unwrap();
        let mut changed = original.clone();
        changed.extend_from_slice(b"\n// changed authority\n");
        fs::write(&path, changed).unwrap();
        assert!(gate_file(&fixture.path, &shell)
            .unwrap_err()
            .message
            .contains("authority changed"));
        fs::write(&path, original).unwrap();
    }
    fs::create_dir_all(fixture.path.join("kernel/src")).unwrap();
    fs::write(fixture.path.join("kernel/src/save.ts"), source()).unwrap();
    assert!(gate_file(&fixture.path, &shell).unwrap().source_checks_run);
}
#[test]
fn cli_usage_failures_keep_exit_two_and_gate_failures_exit_one() {
    let fixture = Fixture::new();
    fixture.authorities();
    for args in [
        vec!["shell-gate"],
        vec!["shell-gate", "--root"],
        vec!["shell-gate", "--json", "--json"],
        vec!["shell-gate", "--unknown"],
    ] {
        let args = args.into_iter().map(String::from).collect::<Vec<_>>();
        assert_eq!(run(&args, &fixture.path).unwrap_err().exit_code, 2);
    }
    let args = vec![
        "shell-gate".to_owned(),
        fixture.path.join("missing").to_string_lossy().into_owned(),
    ];
    assert_eq!(run(&args, &fixture.path).unwrap_err().exit_code, 1);
    let target = fixture.path.join("ok.html");
    fs::write(&target, plain("{}")).unwrap();
    run(
        &[
            "shell-gate".to_owned(),
            target.to_string_lossy().into_owned(),
        ],
        &fixture.path,
    )
    .unwrap();
}

fn oracle_sources() -> Value {
    let root = root();
    let mut files = serde_json::Map::new();
    for name in [
        "scripts/shell-gate.mjs",
        "scripts/lib/payload.mjs",
        "scripts/lib/b86.mjs",
        "scripts/lib/b91.mjs",
        "scripts/lib/unlzma.js",
        "scripts/lib/inflate-raw.js",
    ] {
        let source = fs::read_to_string(root.join(name)).unwrap();
        files.insert(
            name.to_owned(),
            Value::String(
                source
                    .lines()
                    .filter(|line| !line.starts_with("import ") && !line.starts_with("#!"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
        );
    }
    Value::Object(files)
}
fn chrome_oracle(cases: &Value, fixture: &Fixture) -> Value {
    let sources = oracle_sources().to_string().replace('<', "\\u003c");
    let cases = cases.to_string().replace('<', "\\u003c");
    let script = format!(
        r#"try{{const sources={sources};const rows={cases};const load=async source=>{{const u=URL.createObjectURL(new Blob([source],{{type:'text/javascript'}}));try{{return await import(u)}}finally{{URL.revokeObjectURL(u)}}}};const b86=await load(sources['scripts/lib/b86.mjs']),b91=await load(sources['scripts/lib/b91.mjs']);const{{unlzma}}=await load(sources['scripts/lib/unlzma.js']);const{{inflateRaw}}=await load(sources['scripts/lib/inflate-raw.js']);class Bytes extends Uint8Array{{static from(v,enc){{if(typeof v!=='string')return new Bytes(v);if(enc!=='base64')throw Error('unexpected Buffer capability');let t=v.split('=')[0].replace(/[^A-Za-z0-9+/_-]/g,'').replace(/-/g,'+').replace(/_/g,'/');if(t.length%4===1)t=t.slice(0,-1);return new Bytes(Uint8Array.from(atob(t+'='.repeat((4-t.length%4)%4)),c=>c.charCodeAt(0)))}}toString(enc){{if(enc!=='utf8')throw Error('unexpected Buffer conversion');return new TextDecoder('utf-8',{{ignoreBOM:true}}).decode(this)}}}}const Buffer=Bytes;const inflateRawSync=bytes=>new Bytes(inflateRaw(bytes));const deflateRawSync=()=>{{throw Error('oracle cannot compress')}};let active=null;const existsSync=p=>{{if(p!=='repo/kernel/src/save.ts')throw Error('unexpected existence probe '+p);return active.save!==null}};const readFileSync=(p,enc)=>{{if(enc!=='utf8')throw Error('unexpected read encoding');if(p==='fixture')return active.html;if(p==='repo/kernel/src/save.ts'&&active.save!==null)return active.save;throw Error('unexpected read '+p)}};const dirname=()=> 'repo',fileURLToPath=()=> 'gate',join=(...p)=>p.join('/'),process={{argv:[]}};const payloadPrelude=`const Buffer=globalThis.__gateBuffer,inflateRawSync=globalThis.__gateInflate,deflateRawSync=()=>{{throw Error('unexpected pack')}};const b86=globalThis.__gate86,b91=globalThis.__gate91,unlzma=globalThis.__gateLzma;`;Object.assign(globalThis,{{__gateBuffer:Buffer,__gateInflate:inflateRawSync,__gate86:b86,__gate91:b91,__gateLzma:unlzma}});const p=await load(payloadPrelude+sources['scripts/lib/payload.mjs']);globalThis.__gateRead=(...args)=>readFileSync(...args);globalThis.__gateExists=p=>existsSync(p);globalThis.__gateUnpack=p.unpack;globalThis.__gateTypes=p.PAYLOAD_TYPES;globalThis.__gateForbidden=b86.FORBIDDEN;const prelude=`const existsSync=globalThis.__gateExists,readFileSync=globalThis.__gateRead,dirname=()=> 'repo',fileURLToPath=()=> 'gate',join=(...p)=>p.join('/'),FORBIDDEN=globalThis.__gateForbidden,PAYLOAD_TYPES=globalThis.__gateTypes,unpack=globalThis.__gateUnpack,process={{argv:[]}};`;const gate=await load(prelude+sources['scripts/shell-gate.mjs']);const result=rows.map(row=>{{active=row;try{{gate.gateShell('fixture');return{{ok:true}}}}catch(e){{return{{ok:false,error:String(e.message)}}}}}});document.body.textContent=btoa(unescape(encodeURIComponent(JSON.stringify({{result}}))));}}catch(e){{document.body.textContent=btoa(unescape(encodeURIComponent(JSON.stringify({{error:String(e.stack||e)}}))));}}"#
    );
    let html = fixture.path.join("oracle.html");
    fs::write(&html,format!("<!doctype html><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline' blob:; connect-src 'none'\"><body><script type=\"module\">{}{CLOSE}",script.replace("</script", "<\\/script"))).unwrap();
    let chrome = std::env::var_os("BENTOO_CHROME")
        .or_else(|| std::env::var_os("CHROME_PATH"))
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(if cfg!(windows) {
                "C:/Program Files/Google/Chrome/Application/chrome.exe"
            } else if cfg!(target_os = "macos") {
                "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
            } else {
                "/usr/bin/google-chrome"
            })
        });
    let mut child = Command::new(chrome)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--dump-dom",
            "--virtual-time-budget=10000",
            "--proxy-server=http://127.0.0.1:9",
            "--proxy-bypass-list=<-loopback>",
            "--disable-quic",
            "--disable-background-networking",
            "--disable-component-update",
        ])
        .arg(format!(
            "--user-data-dir={}",
            fixture.path.join("profile").display()
        ))
        .arg(reqwest::Url::from_file_path(&html).unwrap().as_str())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let reader = thread::spawn(move || {
        let mut out = vec![];
        stdout
            .by_ref()
            .take(8 * 1024 * 1024 + 1)
            .read_to_end(&mut out)
            .unwrap();
        out
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > Duration::from_secs(40) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("Chrome gate oracle timed out");
        }
        thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success());
    let out = reader.join().unwrap();
    assert!(out.len() <= 8 * 1024 * 1024);
    let out = String::from_utf8(out).unwrap();
    let body = out
        .split_once("<body>")
        .unwrap()
        .1
        .split_once("</body>")
        .unwrap()
        .0;
    let bytes = STANDARD.decode(body.trim()).unwrap_or_else(|_| {
        panic!(
            "no completed gate oracle: {}",
            out.chars().take(2000).collect::<String>()
        )
    });
    serde_json::from_slice(&bytes).unwrap()
}
#[test]
#[ignore = "requires native Chrome; executes the complete original gate and payload readers"]
fn chrome_complete_original_shell_gate_matches_native_valid_and_hostile_cases() {
    let fixture = Fixture::new();
    let save = source();
    let mut rows = vec![];
    let mut add = |name: String, html: String, source: Option<String>| {
        rows.push(json!({"name":name,"html":html,"save":source}))
    };
    add("uncompressed".into(), plain(""), Some(save.clone()));
    add("vendored".into(), plain("{}"), None);
    for kind in ["bento/deflate-b64", "bento/deflate-b86", "bento/lzma-b91"] {
        add(
            format!("full-{kind}"),
            packed(kind, RT.as_bytes(), Some(CSS.as_bytes())),
            Some(save.clone()),
        );
        add(
            format!("optional-css-{kind}"),
            packed(kind, RT.as_bytes(), None),
            None,
        );
    }
    for (name, html) in hostile_cases() {
        add(name, html, Some(save.clone()));
    }
    for text in [
        "null",
        "1e400",
        r#""\ud800""#,
        r#"{"duplicate":1,"duplicate":2}"#,
        "\u{feff}{}\u{2028}",
    ] {
        add(format!("json-{text}"), plain(text), None);
    }
    add(
        "deep-json".into(),
        plain(&format!("{}0{}", "[".repeat(3000), "]".repeat(3000))),
        None,
    );
    add(
        "lzma-ignored-prefix".into(),
        ignored_lzma_prefix_shell(),
        None,
    );
    for extra in [
        "<SCRIPT type=\"application/bento+lang\" id=\"extra\">{}</SCRIPT\u{00a0}>".to_owned(),
        "<script中>not data</SCRIPT>".to_owned(),
        "<ſcript>not a script</SCRIPT>".to_owned(),
        format!("<script type=\"application/bento+lang\" id='bento-doc'>{{}}{CLOSE}"),
    ] {
        add(
            "scanner-edge".into(),
            plain("{}").replace("</head>", &format!("{extra}</head>")),
            None,
        );
    }
    for value in [
        "replace(/</g, '\\\\u003c')",
        "previewAllowed(body)",
        "parseEnvelope(body) === null",
        "!encrypted",
        "previewIsSafe(host.innerHTML)",
        "PREVIEW_REMOVER",
        "removeChild",
        "insertBefore(remover, host.nextSibling)",
    ] {
        add(
            format!("source-{value}"),
            plain("{}"),
            Some(save.replace(value, "REMOVED_SOURCE_GUARD")),
        );
    }
    add(
        "source-js-whitespace".into(),
        plain("{}"),
        Some(save.replace(
            "previewAllowed(body)",
            "previewAllowed\u{feff}(\u{feff}body\u{feff})",
        )),
    );
    add(
        "invalid-utf8-runtime".into(),
        packed(
            "bento/deflate-b64",
            [RT.as_bytes(), &[0xff]].concat().as_slice(),
            Some(CSS.as_bytes()),
        ),
        None,
    );
    let frozen = root().join("home/fixtures/gate1/real/slides-1.2.10/Bento_Slides.bento.html");
    add(
        "frozen-real-release".into(),
        fs::read_to_string(frozen).unwrap(),
        Some(save),
    );
    let oracle = chrome_oracle(&json!(rows), &fixture);
    assert!(oracle.get("error").is_none(), "{oracle}");
    let results = oracle["result"].as_array().unwrap();
    assert_eq!(results.len(), rows.len());
    let (mut passed, mut refused) = (0, 0);
    for (row, expected) in rows.iter().zip(results) {
        let native = check_html(row["html"].as_str().unwrap(), row["save"].as_str());
        let want = expected["ok"].as_bool().unwrap();
        assert_eq!(
            native.is_ok(),
            want,
            "{}: original={expected},native={native:?}",
            row["name"]
        );
        if want {
            passed += 1
        } else {
            refused += 1;
            assert_eq!(native.unwrap_err().exit_code, 1);
        }
    }
    assert!(passed >= 16 && refused >= 25);
    eprintln!(
        "complete original shell-gate oracle: {} cases ({passed} accepted, {refused} refused)",
        rows.len()
    );
}
