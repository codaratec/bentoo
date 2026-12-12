// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Reuse the actual native modules; no browser, package or filesystem stubs.
#![allow(dead_code)]
#[path = "../src/browser.rs"]
mod browser;
#[path = "../src/deps.rs"]
mod deps;
#[path = "../src/frontend.rs"]
mod frontend;
#[path = "../src/pack.rs"]
mod pack;
#[path = "../src/qr_page.rs"]
mod qr_page;
#[path = "../recipe_hash.rs"]
mod recipe_hash;
#[path = "../src/runtime.rs"]
mod runtime;
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use browser::Browser;
use qr_page::*;
use serde_json::{json, Value};
use sha2::Digest;
use std::{
    collections::BTreeMap,
    ffi::{c_char, c_int, c_uint, c_ulong, c_void, CString},
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
struct Fixture {
    parent: PathBuf,
    path: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let path = parent.join(format!(
            "bentoo-qr-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self { parent, path }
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
                .starts_with("bentoo-qr-test-")
        {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
fn sample_svg() -> String {
    "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 29 29\" shape-rendering=\"crispEdges\"><path fill=\"#ffffff\" d=\"M0 0h29v29H0z\"/><path stroke=\"#000000\" d=\"M4 4.5h7\"/></svg>\n".to_owned()
}
#[test]
fn qr_branding_changes_only_the_reviewed_text_and_preserves_identity_and_format() {
    let value = json!({"format":"bento/slides","docId":"stable","slides":[{}, {"elements":[{}, {"html":"Real Bento decks carry their own editor."}]}]});
    let old = value.to_string();
    let branded = brand_document(&old).unwrap();
    let mut expected = value;
    expected["slides"][1]["elements"][1]["html"] =
        json!("Real bentoo decks carry their own editor.");
    assert_eq!(serde_json::from_str::<Value>(&branded).unwrap(), expected);
    assert_eq!(
        branded,
        old.replacen("Real Bento decks", "Real bentoo decks", 1)
    );
    assert!(brand_document(&branded).is_err());
    assert!(brand_document("{}").is_err());
}
#[test]
fn qr_template_hash_matches_browser_normalized_text_and_rejects_unsafe_placeholders() {
    let template = fs::read_to_string(root().join("site-src/q.html")).unwrap();
    let (a, hash_a) = assemble(&template, "AA_-", &sample_svg()).unwrap();
    let (b, hash_b) = assemble(
        &template.replace("\r\n", "\n").replace('\n', "\r\n"),
        "AA_-",
        &sample_svg(),
    )
    .unwrap();
    assert_eq!(a, b);
    assert_eq!(hash_a, hash_b);
    for bad in [
        template.replace("__PAYLOAD__", "missing"),
        template.replace("__QR_SVG__", "__QR_SVG____QR_SVG__"),
        template.replace("__SCRIPT_HASH__", "wrong"),
        template.replace(
            "</body>",
            &format!("<script>evil(){} </body>", concat!("</scr", "ipt>")),
        ),
    ] {
        assert!(assemble(&bad, "AA_-", &sample_svg()).is_err());
    }
    assert!(assemble(&template, "<bad>", &sample_svg()).is_err());
}
#[test]
fn qr_svg_grammar_refuses_active_or_remote_content() {
    validate_svg(&sample_svg()).unwrap();
    for value in [
        sample_svg().replace(
            "<path stroke",
            "<image href=\"https://example.invalid/x\"/><path stroke",
        ),
        sample_svg().replace("<svg xmlns", "<svg onload=\"evil()\" xmlns"),
        sample_svg().replace("#000000", "url(https://example.invalid/x)"),
        format!("{}<script>evil(){}", sample_svg(), concat!("</scr", "ipt>")),
    ] {
        assert!(validate_svg(&value).is_err());
    }
}
#[test]
fn qr_authority_builder_rig_and_source_archive_mutations_fail_closed() {
    check_authorities(&root()).unwrap();
    let fixture = Fixture::new();
    for path in [
        "scripts/build-qr-page.mjs",
        "scripts/test-qr-page-browser.mjs",
        "slides/package-lock.json",
    ] {
        let dest = fixture.path.join(path);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(root().join(path), dest).unwrap();
    }
    check_authorities(&fixture.path).unwrap();
    for path in [
        "scripts/build-qr-page.mjs",
        "scripts/test-qr-page-browser.mjs",
    ] {
        let path = fixture.path.join(path);
        let original = fs::read(&path).unwrap();
        let mut bad = original.clone();
        bad.extend_from_slice(b"\n// changed original algorithm\n");
        fs::write(&path, bad).unwrap();
        assert!(check_authorities(&fixture.path).is_err());
        fs::write(path, original).unwrap();
    }
    let path = fixture.path.join("slides/package-lock.json");
    let mut lock: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    lock["packages"]["node_modules/qrcode"]["integrity"] = json!("sha512-mutated");
    fs::write(path, lock.to_string()).unwrap();
    assert!(check_authorities(&fixture.path).is_err());
}
#[test]
fn qr_bundle_inputs_are_owned_exact_bytes_and_cannot_leave_external_imports() {
    let fixture = Fixture::new();
    let input = fixture.path.join("entry.js");
    fs::write(&input, "export const x=1").unwrap();
    let hash = format!("{:x}", sha2::Sha256::digest(fs::read(&input).unwrap()));
    let allowed = BTreeMap::from([(input.canonicalize().unwrap(), hash)]);
    let valid = json!({"inputs":{"entry.js":{}},"outputs":{"out.js":{"imports":[],"exports":[]}}});
    validate_bundle(&valid, &fixture.path, &allowed).unwrap();
    fs::write(&input, "changed").unwrap();
    assert!(validate_bundle(&valid, &fixture.path, &allowed).is_err());
    let outside = fixture.parent.join("unowned-qr-test.js");
    assert!(validate_bundle(
        &json!({"inputs":{outside.to_string_lossy():{}}}),
        &fixture.path,
        &allowed
    )
    .is_err());
}
#[test]
fn qr_atomic_output_does_not_follow_a_link_or_replace_a_directory() {
    let fixture = Fixture::new();
    let target = fixture.path.join("out/index.html");
    write_output(&target, "first").unwrap();
    write_output(&target, "second").unwrap();
    assert_eq!(fs::read_to_string(&target).unwrap(), "second");
    assert!(write_output(&fixture.path, "bad").is_err());
    #[cfg(any(windows, unix))]
    {
        let linked = fixture.path.join("linked.html");
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(&target, &linked).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, &linked).unwrap();
        assert!(write_output(&linked, "outside").is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "second");
    }
}
#[test]
fn qr_stale_recipe_refuses_before_replacing_an_existing_output() {
    let fixture = Fixture::new();
    let manifest = root().join("tools/bentoo-cli");
    let target = fixture.path.join("tools/bentoo-cli");
    let mut copied = BTreeMap::new();
    frontend::copy_tree(&manifest.join("src"), &target.join("src"), &mut copied).unwrap();
    for name in [
        "Cargo.toml",
        "Cargo.lock",
        "native-tools.lock.json",
        "worker-tools.lock.json",
        "browser-assets.d.ts",
        "build.rs",
        "recipe_hash.rs",
    ] {
        fs::copy(manifest.join(name), target.join(name)).unwrap();
    }
    check_recipe(&fixture.path).unwrap();
    let changed = target.join("src/qr_page.rs");
    let mut bytes = fs::read(&changed).unwrap();
    bytes.extend_from_slice(b"\n// stale builder recipe\n");
    fs::write(changed, bytes).unwrap();
    let out = fixture.path.join("sentinel.html");
    fs::write(&out, "sentinel must remain").unwrap();
    assert!(build(&fixture.path, &out).is_err());
    assert_eq!(fs::read_to_string(out).unwrap(), "sentinel must remain");
}

// The original builder calls Node's C-zlib API. This independent reference uses
// the same public deflateInit2(level9, raw, mem8, default-strategy) contract.
#[repr(C)]
struct ZStream {
    next_in: *mut u8,
    avail_in: c_uint,
    total_in: c_ulong,
    next_out: *mut u8,
    avail_out: c_uint,
    total_out: c_ulong,
    msg: *mut c_char,
    state: *mut c_void,
    zalloc: Option<unsafe extern "C" fn(*mut c_void, c_uint, c_uint) -> *mut c_void>,
    zfree: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    opaque: *mut c_void,
    data_type: c_int,
    adler: c_ulong,
    reserved: c_ulong,
}
#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *mut c_void;
    fn FreeLibrary(library: *mut c_void) -> c_int;
}
#[cfg(unix)]
#[cfg_attr(target_os = "linux", link(name = "dl"))]
unsafe extern "C" {
    fn dlopen(path: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlclose(library: *mut c_void) -> c_int;
}
struct Zlib(*mut c_void);
impl Zlib {
    fn open() -> Self {
        let paths = if let Some(path) = std::env::var_os("BENTOO_ZLIB") {
            vec![PathBuf::from(path)]
        } else if cfg!(windows) {
            vec![
                PathBuf::from("C:/softwares/Git/mingw64/bin/zlib1.dll"),
                PathBuf::from("C:/Program Files/Git/mingw64/bin/zlib1.dll"),
            ]
        } else if cfg!(target_os = "macos") {
            vec![PathBuf::from("/usr/lib/libz.1.dylib")]
        } else {
            vec![PathBuf::from("libz.so.1"), PathBuf::from("libz.so")]
        };
        for path in paths {
            #[cfg(windows)]
            let handle = {
                use std::os::windows::ffi::OsStrExt;
                let wide = path
                    .as_os_str()
                    .encode_wide()
                    .chain(Some(0))
                    .collect::<Vec<_>>();
                unsafe { LoadLibraryW(wide.as_ptr()) }
            };
            #[cfg(unix)]
            let handle = {
                let path = CString::new(path.to_string_lossy().as_bytes()).unwrap();
                unsafe { dlopen(path.as_ptr(), 2) }
            };
            if !handle.is_null() {
                return Self(handle);
            }
        }
        panic!("reference zlib unavailable; set BENTOO_ZLIB to its native library")
    }
    fn symbol(&self, name: &str) -> *mut c_void {
        let name = CString::new(name).unwrap();
        #[cfg(windows)]
        let pointer = unsafe { GetProcAddress(self.0, name.as_ptr()) };
        #[cfg(unix)]
        let pointer = unsafe { dlsym(self.0, name.as_ptr()) };
        assert!(!pointer.is_null());
        pointer
    }
}
impl Drop for Zlib {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            FreeLibrary(self.0);
        };
        #[cfg(unix)]
        unsafe {
            dlclose(self.0);
        };
    }
}
fn reference_deflate(text: &str) -> Vec<u8> {
    type Init = unsafe extern "C" fn(
        *mut ZStream,
        c_int,
        c_int,
        c_int,
        c_int,
        c_int,
        *const c_char,
        c_int,
    ) -> c_int;
    type Run = unsafe extern "C" fn(*mut ZStream, c_int) -> c_int;
    type End = unsafe extern "C" fn(*mut ZStream) -> c_int;
    type Version = unsafe extern "C" fn() -> *const c_char;
    let library = Zlib::open();
    let init: Init = unsafe { std::mem::transmute(library.symbol("deflateInit2_")) };
    let run: Run = unsafe { std::mem::transmute(library.symbol("deflate")) };
    let end: End = unsafe { std::mem::transmute(library.symbol("deflateEnd")) };
    let version: Version = unsafe { std::mem::transmute(library.symbol("zlibVersion")) };
    let mut stream: ZStream = unsafe { std::mem::zeroed() };
    let mut out = vec![0u8; text.len() * 2 + 64];
    stream.next_in = text.as_ptr() as *mut u8;
    stream.avail_in = text.len().try_into().unwrap();
    stream.next_out = out.as_mut_ptr();
    stream.avail_out = out.len().try_into().unwrap();
    assert_eq!(
        unsafe {
            init(
                &mut stream,
                9,
                8,
                -15,
                8,
                0,
                version(),
                std::mem::size_of::<ZStream>() as c_int,
            )
        },
        0
    );
    let status = unsafe { run(&mut stream, 4) };
    let finished = unsafe { end(&mut stream) };
    assert_eq!(status, 1);
    assert_eq!(finished, 0);
    assert_eq!(stream.total_in as usize, text.len());
    out.truncate(stream.total_out as usize);
    out
}

fn open_file(browser: &Browser, path: &Path) -> browser::Page {
    let mut page = browser.page().unwrap();
    page.command("Page.enable", json!({})).unwrap();
    page.command("Runtime.enable", json!({})).unwrap();
    page.command("Network.enable", json!({})).unwrap();
    page.command(
        "Fetch.enable",
        json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"}]}),
    )
    .unwrap();
    page.command("Page.addScriptToEvaluateOnNewDocument",json!({"source":"window.__qrCsp=[];addEventListener('securitypolicyviolation',e=>__qrCsp.push(e.violatedDirective));"})).unwrap();
    page.command(
        "Page.navigate",
        json!({"url":reqwest::Url::from_file_path(path).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    page
}
fn original_builder_html(root: &Path, document: &str, payload: &str, template: &str) -> String {
    let tools = deps::prepare_with_sources(root, &["qrcode"]).unwrap();
    let stage = frontend::Stage::new().unwrap();
    let source = fs::read_to_string(root.join("scripts/build-qr-page.mjs"))
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with("import ") && !line.starts_with("#!"))
        .collect::<Vec<_>>()
        .join("\n");
    let native = STANDARD.encode(reference_deflate(document));
    assert_eq!(
        URL_SAFE_NO_PAD.encode(STANDARD.decode(&native).unwrap()),
        payload
    );
    let import_path = tools
        .modules
        .join("qrcode/lib/browser.js")
        .to_string_lossy()
        .into_owned();
    let import_path = import_path
        .strip_prefix(r"\\?\")
        .unwrap_or(&import_path)
        .replace('\\', "/");
    let prelude = format!(
        r#"import ActualQRCode from {import};const send=self.postMessage.bind(self);const expectedDoc={document},compressed={compressed},template={template};let saved=null,reads=0,writes=0,compressions=0,qrCalls=0;const expectedBody=template.replace('__PAYLOAD__',{payload}).match(/<script>([\s\S]*?)<\/script>/)[1];const expectedHash=btoa(String.fromCharCode(...new Uint8Array(await crypto.subtle.digest('SHA-256',new TextEncoder().encode(expectedBody)))));const deflateRawSync=(input,opts)=>{{if(input!==expectedDoc||JSON.stringify(opts)!=='{{"level":9}}')throw Error('original deflate input/options drift');compressions++;return{{toString:enc=>{{if(enc!=='base64')throw Error('base64 capability drift');return compressed}}}}}};const createHash=name=>{{if(name!=='sha256')throw Error('hash algorithm drift');let value;return{{update(text){{value=text;return this}},digest(enc){{if(enc!=='base64'||value!==expectedBody)throw Error('original script hashing drift');return expectedHash}}}}}};const fileURLToPath=()=> 'repo/scripts/build-qr-page.mjs',dirname=p=>p.slice(0,p.lastIndexOf('/'))||'.',join=(...p)=>p.join('/'),process={{argv:['native','builder','out/index.html']}};const createRequire=p=>{{if(p!=='repo/slides/package.json')throw Error('package resolution drift');return name=>{{if(name!=='qrcode')throw Error('unexpected package');return{{toString:async(url,opts)=>{{qrCalls++;if(url!=={url}||JSON.stringify(opts)!=='{{"type":"svg","errorCorrectionLevel":"M"}}')throw Error('original QR URL/options drift');return ActualQRCode.toString(url,opts)}}}}}}}};const readFileSync=(path,enc)=>{{if(path!=='repo/site-src/q.html'||enc!=='utf8')throw Error('template read drift');reads++;return template}};const mkdirSync=(path,opts)=>{{if(path!=='out'||opts.recursive!==true)throw Error('mkdir drift')}};const writeFileSync=(path,html)=>{{if(path!=='out/index.html')throw Error('output drift');writes++;saved=html}};
{source}
if(reads!==1||writes!==1||compressions!==1||qrCalls!==1)throw Error('original builder completion was incomplete');send({{kind:'original',html:saved,doc:JSON.stringify(doc)}});"#,
        import = serde_json::to_string(&import_path).unwrap(),
        document = serde_json::to_string(document).unwrap(),
        compressed = serde_json::to_string(&native).unwrap(),
        template = serde_json::to_string(template).unwrap(),
        payload = serde_json::to_string(payload).unwrap(),
        url = serde_json::to_string(&format!("https://bento.page/q#{payload}")).unwrap()
    );
    let entry = stage.path.join("oracle.js");
    let bundle = stage.path.join("oracle-bundle.js");
    fs::write(&entry, prelude).unwrap();
    let result = Command::new(&tools.esbuild)
        .arg(&entry)
        .args([
            "--bundle",
            "--format=esm",
            "--platform=browser",
            "--target=chrome120",
        ])
        .arg(format!("--outfile={}", bundle.display()))
        .env_remove("NODE_PATH")
        .env_remove("NODE_OPTIONS")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let browser = Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let holder = stage.path.join("holder.html");
    fs::write(&holder,"<!doctype html><meta charset=utf-8><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src blob:; worker-src blob:; connect-src 'none'\">").unwrap();
    let mut page = open_file(&browser, &holder);
    let script = fs::read_to_string(bundle).unwrap();
    page.evaluate(&format!("window.__original=[];window.__originalErrors=[];const worker=new Worker(URL.createObjectURL(new Blob([{}],{{type:'text/javascript'}})),{{type:'module'}});worker.onmessage=e=>__original.push(e.data);worker.onerror=e=>__originalErrors.push(String(e.message));true",serde_json::to_string(&script).unwrap())).unwrap();
    page.wait("__original.length>0||__originalErrors.length>0")
        .unwrap();
    let result = page
        .evaluate("({results:__original,errors:__originalErrors})")
        .unwrap();
    assert_eq!(result["errors"], json!([]), "{result}");
    assert_eq!(result["results"].as_array().unwrap().len(), 1);
    assert_eq!(result["results"][0]["doc"], document);
    assert_eq!(result["results"][0]["kind"], "original");
    result["results"][0]["html"].as_str().unwrap().to_owned()
}

#[test]
#[ignore = "requires native esbuild/Chrome and reference zlib; generates and independently decodes the real QR page"]
fn qr_complete_original_builder_svg_decode_csp_and_hostile_browser_roundtrip() {
    let root = root();
    check_recipe(&root).unwrap();
    let fixture = Fixture::new();
    let (legacy_html, legacy) = generate_original_for_test(&root).unwrap();
    let canonical = fs::read_to_string(root.join("site-src/q.html"))
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(
        original_builder_html(&root, &legacy.document_json, &legacy.payload, &canonical),
        legacy_html
    );
    let target = fixture.path.join("q/index.html");
    let report = build_checked(&root, &target).unwrap();
    let html = fs::read_to_string(&target).unwrap();
    assert!(report.browser_checked);
    assert_eq!(report.legacy_document_json, legacy.document_json);
    assert_eq!(
        report.document_json,
        brand_document(&legacy.document_json).unwrap()
    );
    assert_eq!(
        URL_SAFE_NO_PAD.encode(reference_deflate(&report.document_json)),
        report.payload
    );
    let modules = root.join("tools/bentoo-cli/.cache/node_modules");
    let lock: Value =
        serde_json::from_slice(&fs::read(root.join("slides/package-lock.json")).unwrap()).unwrap();
    let copied = BTreeMap::from([(
        modules.join("qrcode/lib/browser.js"),
        format!("{:x}", sha2::Sha256::digest(b"tampered staged source")),
    )]);
    assert!(verify_package_copy(
        &modules,
        "qrcode",
        lock["packages"]["node_modules/qrcode"]["integrity"]
            .as_str()
            .unwrap(),
        &copied
    )
    .is_err());
    let browser = Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = open_file(&browser, &target);
    let pixels=page.evaluate("(async()=>{const svg=document.querySelector('.qr svg'),size=Number(svg.viewBox.baseVal.width)*4;const image=new Image();image.src='data:image/svg+xml;base64,'+btoa(new XMLSerializer().serializeToString(svg));await new Promise((resolve,reject)=>{image.onload=resolve;image.onerror=reject});const canvas=document.createElement('canvas');canvas.width=canvas.height=size;const ctx=canvas.getContext('2d');ctx.drawImage(image,0,0,size,size);const rgba=ctx.getImageData(0,0,size,size).data,gray=new Uint8Array(size*size);for(let i=0;i<gray.length;i++)gray[i]=rgba[4*i];let binary='';for(let i=0;i<gray.length;i+=4096)binary+=String.fromCharCode(...gray.subarray(i,i+4096));return{size,data:btoa(binary)}})()").unwrap();
    let size = pixels["size"].as_u64().unwrap() as usize;
    let pixels = STANDARD.decode(pixels["data"].as_str().unwrap()).unwrap();
    let mut decoder = quircs::Quirc::default();
    let codes = decoder.identify(size, size, &pixels).collect::<Vec<_>>();
    assert_eq!(codes.len(), 1);
    let decoded = codes.into_iter().next().unwrap().unwrap().decode().unwrap();
    assert_eq!(String::from_utf8(decoded.payload).unwrap(), report.url);
    let expected: Value = serde_json::from_str(&report.document_json).unwrap();
    let actual=page.evaluate(&format!("(async()=>{{const payload={};const stream=new Blob([Uint8Array.from(atob(payload.replace(/-/g,'+').replace(/_/g,'/')),c=>c.charCodeAt(0))]).stream().pipeThrough(new DecompressionStream('deflate-raw'));return JSON.parse(await new Response(stream).text())}})()",serde_json::to_string(&report.payload).unwrap())).unwrap();
    assert_eq!(actual, expected);
    page.command("Page.close", json!({})).unwrap();
    let corrupted = fixture.path.join("corrupted.html");
    let bad = html.replacen("const FALLBACK", "window.__qrInjected=1;const FALLBACK", 1);
    fs::write(&corrupted, bad).unwrap();
    let mut page = open_file(&browser, &corrupted);
    page.wait("__qrCsp.some(d=>d.startsWith('script-src'))")
        .unwrap();
    assert_eq!(
        page.evaluate(
            "window.__qrInjected===undefined&&document.getElementById('play').onclick===null"
        )
        .unwrap(),
        true
    );
    page.command("Page.close", json!({})).unwrap();
    let injected = fixture.path.join("injected.html");
    fs::write(
        &injected,
        html.replace(
            "</body>",
            &format!(
                "<script>window.__qrInjected=1{} </body>",
                concat!("</scr", "ipt>")
            ),
        ),
    )
    .unwrap();
    let mut page = open_file(&browser, &injected);
    page.wait("__qrCsp.some(d=>d.startsWith('script-src'))")
        .unwrap();
    assert_eq!(page.evaluate("window.__qrInjected===undefined&&typeof document.getElementById('play').onclick==='function'").unwrap(),true);
    page.command("Page.close", json!({})).unwrap();
    eprintln!("QR page: complete original builder byte parity, reference zlib9, original SVG server/browser parity, independent quircs raster decode, fragment JSON roundtrip, original hostile HTTP rows and two real CSP negative controls passed");
}
