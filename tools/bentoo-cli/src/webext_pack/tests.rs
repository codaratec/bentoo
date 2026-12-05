// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn png(size: u32, colour: u8) -> Vec<u8> {
    let mut b = vec![0; 26];
    b[..8].copy_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    b[16..20].copy_from_slice(&size.to_be_bytes());
    b[20..24].copy_from_slice(&size.to_be_bytes());
    b[24] = 8;
    b[25] = colour;
    b
}
fn fixture() -> inputs::Tree {
    let mut files=BTreeMap::from([("manifest.json".into(),serde_json::to_vec(&json!({"manifest_version":3,"name":"__MSG_appName__","version":"1.0.0","description":"__MSG_appDesc__","default_locale":"en","icons":{"16":"icons/icon-16.png","32":"icons/icon-32.png","48":"icons/icon-48.png","128":"icons/icon-128.png"},"background":{"service_worker":"src/main.js"},"options_page":"src/view.html#settings","permissions":["storage"]})).unwrap()),("src/main.js".into(),b"export const ready=true;\n".to_vec()),("src/ui.css".into(),b":root{--ink:#0D1B2E}".to_vec()),("src/view.html".into(),b"<!doctype html><script src='main.js'></script>".to_vec()),("icons/icon.svg".into(),b"<svg xmlns='http://www.w3.org/2000/svg'></svg>".to_vec()),("_locales/en/messages.json".into(),serde_json::to_vec(&json!({"appName":{"message":"bentoo/home"},"appDesc":{"message":"local office files"}})).unwrap()),("README.md".into(),b"excluded private prose".to_vec()),("probe/runner.html".into(),b"excluded capability probe".to_vec()),("src/id/vendor/noble-hashes/VENDOR.json".into(),b"{\"excluded\":true}".to_vec())]);
    for n in [16, 32, 48, 128] {
        files.insert(format!("icons/icon-{n}.png"), png(n, 6));
    }
    make_tree(files)
}
fn make_tree(files: BTreeMap<String, Vec<u8>>) -> inputs::Tree {
    fn walk(files: &BTreeMap<String, Vec<u8>>, prefix: &str, out: &mut Vec<String>) {
        let mut names = BTreeSet::new();
        for key in files.keys() {
            if let Some(rest) = key.strip_prefix(prefix) {
                if let Some(name) = rest.split('/').next() {
                    names.insert(name.to_string());
                }
            }
        }
        let mut names = names.into_iter().collect::<Vec<_>>();
        names.sort_by(|a, b| inputs::js_sort(a, b));
        for name in names {
            let path = format!("{prefix}{name}");
            if files.contains_key(&path) {
                out.push(path)
            } else {
                walk(files, &format!("{path}/"), out)
            }
        }
    }
    let mut all = vec![];
    walk(&files, "", &mut all);
    let source =
        String::from_utf8(inputs::read(&root().join(SOURCE), 512 * 1024).unwrap()).unwrap();
    inputs::Tree::fixture(all, files, source)
}
fn edit_manifest(tree: &mut inputs::Tree, f: impl FnOnce(&mut Value)) {
    let mut m: Value = serde_json::from_slice(&tree.files["manifest.json"]).unwrap();
    f(&mut m);
    tree.files
        .insert("manifest.json".into(), serde_json::to_vec(&m).unwrap());
}
#[test]
fn webext_zip_fields_crc_order_and_contents() {
    assert_eq!(archive::crc32(b"123456789"), 0xcbf43926);
    assert_eq!(archive::crc32(b""), 0);
    let bytes = archive::zip(&[
        ("first.js", b"hello hello hello"),
        ("_locales/zh_CN/messages.json", "中文😀".as_bytes()),
    ])
    .unwrap();
    assert_eq!(
        bytes,
        archive::zip(&[
            ("first.js", b"hello hello hello"),
            ("_locales/zh_CN/messages.json", "中文😀".as_bytes())
        ])
        .unwrap()
    );
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    assert_eq!(zip.len(), 2);
    for (i, (name, expected)) in [
        ("first.js", b"hello hello hello".as_slice()),
        ("_locales/zh_CN/messages.json", "中文😀".as_bytes()),
    ]
    .into_iter()
    .enumerate()
    {
        use std::io::Read;
        let mut f = zip.by_index(i).unwrap();
        assert_eq!(f.name(), name);
        // The original literal 0x2821 is 2000, despite its 2020 comment.
        assert_eq!(f.last_modified().unwrap().year(), 2000);
        assert_eq!(f.last_modified().unwrap().month(), 1);
        assert_eq!(f.last_modified().unwrap().day(), 1);
        let mut b = vec![];
        f.read_to_end(&mut b).unwrap();
        assert_eq!(b, expected);
        assert_eq!(f.crc32(), archive::crc32(expected));
    }
    assert_eq!(
        &bytes[bytes.len() - 22..bytes.len() - 18],
        &[0x50, 0x4b, 0x05, 0x06]
    );
}
#[test]
fn webext_complete_native_validation_and_utf16_boundaries() {
    let tree = fixture();
    let report = validate::validate(&tree).unwrap();
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    assert_eq!(report.excluded.len(), 3);
    let mut t = fixture();
    let en = json!({"appName":{"message":"bentoo/home"},"appDesc":{"message":"😀".repeat(66)}});
    t.files.insert(
        "_locales/en/messages.json".into(),
        en.to_string().into_bytes(),
    );
    assert!(validate::validate(&t).unwrap().problems.is_empty());
    let en = json!({"appName":{"message":"bentoo/home"},"appDesc":{"message":"😀".repeat(67)}});
    t.files.insert(
        "_locales/en/messages.json".into(),
        en.to_string().into_bytes(),
    );
    let problems = validate::validate(&t).unwrap().problems;
    assert!(problems
        .iter()
        .any(|s| s == "en description is 134 chars; the store truncates at 132"));
    assert!(problems
        .iter()
        .any(|s| s == "description is 134 chars; the store truncates at 132"));
    let mut t = fixture();
    t.files.insert(
        "src/main.js".into(),
        "const ink='#abcé';".as_bytes().to_vec(),
    );
    assert!(
        validate::validate(&t)
            .unwrap()
            .problems
            .iter()
            .any(|p| p.contains("literal colour")),
        "JS ASCII word boundary must see #abc before a non-ASCII character"
    );
    let mut t = fixture();
    t.files.insert(
        "src/main.js".into(),
        "\u{feff}// #abcdef\nchrome.action.setBadgeBackgroundColor({color:'#123456'});"
            .as_bytes()
            .to_vec(),
    );
    assert!(validate::validate(&t).unwrap().problems.is_empty());
}
#[test]
fn webext_original_refusal_families() {
    let cases: [fn(&mut inputs::Tree); 12] = [
        |t| {
            t.all.push("private.txt".into());
        },
        |t| {
            t.files.insert("icons/icon-16.png".into(), png(16, 2));
        },
        |t| {
            t.files.insert("icons/icon-16.png".into(), vec![0; 25]);
        },
        |t| {
            t.files.insert(
                "icons/icon.svg".into(),
                b"<svg><!-- --flag --></svg>".to_vec(),
            );
        },
        |t| {
            t.files
                .insert("icons/icon.svg".into(), b"<SVG></SVG>".to_vec());
        },
        |t| {
            t.files
                .insert("src/main.js".into(), b"const ink='#ffffff'".to_vec());
        },
        |t| {
            edit_manifest(t, |m| m["manifest_version"] = json!(2));
        },
        |t| {
            edit_manifest(t, |m| m["version"] = json!("0.0.1"));
        },
        |t| {
            edit_manifest(t, |m| m["icons"]["16"] = Value::Null);
        },
        |t| {
            edit_manifest(t, |m| {
                m["options_page"] = json!("src/missing.html?q=1#settings")
            });
        },
        |t| {
            edit_manifest(t, |m| m["permissions"] = json!(["alarms"]));
        },
        |t| {
            edit_manifest(t, |m| m["default_locale"] = json!("missing"));
        },
    ];
    for (i, edit) in cases.into_iter().enumerate() {
        let mut tree = fixture();
        edit(&mut tree);
        assert!(
            !validate::validate(&tree).unwrap().problems.is_empty(),
            "original refusal family {i} was silently dropped"
        );
    }
    let mut t = fixture();
    edit_manifest(&mut t, |m| m["permissions"] = json!(["downloads.ui"]));
    t.files.insert(
        "src/main.js".into(),
        b"chrome.downloads.setUiOptions({enabled:false});".to_vec(),
    );
    assert!(validate::validate(&t).unwrap().problems.is_empty());
}
#[test]
fn webext_real_tree_valid_and_all_bytes_are_receipted() {
    let tree = inputs::Tree::capture(&root()).unwrap();
    let v = validate::validate(&tree).unwrap();
    assert!(v.problems.is_empty(), "{:?}", v.problems);
    assert!(v.payload.len() > 80);
    for p in v.payload {
        let receipt = tree.receipt(&p).unwrap();
        assert_eq!(receipt.sha256, inputs::hash(tree.bytes(&p).unwrap()));
    }
    tree.recheck().unwrap();
}
#[test]
fn webext_source_membership_bytes_and_whole_recipe_drift_refuse() {
    let mut source = fixture();
    source
        .files
        .insert("probe/extra-icon.png".into(), png(32, 6));
    source.files.insert(
        "_locales/en-US/messages.json".into(),
        json!({"appDesc":{"message":"x".repeat(133)}})
            .to_string()
            .into_bytes(),
    );
    edit_manifest(&mut source, |m| {
        m["icons"]["64"] = json!("probe/extra-icon.png")
    });
    let source = make_tree(source.files);
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    fs::create_dir(stage.path.join("scripts")).unwrap();
    fs::write(
        stage.path.join("scripts").join("pack-webext.mjs"),
        &source.authority,
    )
    .unwrap();
    let base = stage.path.join("home").join("webext");
    fs::create_dir_all(&base).unwrap();
    for (name, bytes) in &source.files {
        let mut path = base.clone();
        for component in name.split('/') {
            path.push(component)
        }
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let tree = inputs::Tree::capture(&stage.path).unwrap();
    assert_eq!(tree.bytes("probe/extra-icon.png").unwrap(), png(32, 6));
    assert!(tree.bytes("_locales/en-US/messages.json").is_ok());
    let validation = validate::validate(&tree).unwrap();
    assert!(validation
        .problems
        .iter()
        .any(|p| p == "probe/extra-icon.png is 32x32 but is declared as the 64px icon"));
    assert!(validation
        .problems
        .iter()
        .any(|p| p == "en-US description is 133 chars; the store truncates at 132"));
    assert!(!validation.payload.contains(&"probe/extra-icon.png".into()));
    tree.recheck().unwrap();
    fs::write(base.join("src").join("main.js"), b"changed valid code").unwrap();
    assert!(tree.recheck().is_err());
    fs::write(
        base.join("src").join("main.js"),
        source.bytes("src/main.js").unwrap(),
    )
    .unwrap();
    tree.recheck().unwrap();
    fs::write(base.join("icons").join("unreviewed.gif"), b"unexpected").unwrap();
    assert!(tree.recheck().is_err());
    fs::remove_file(base.join("icons").join("unreviewed.gif")).unwrap();
    tree.recheck().unwrap();
    fs::write(
        stage.path.join("scripts").join("pack-webext.mjs"),
        format!(
            "{}\n// changed original validation recipe\n",
            source.authority
        ),
    )
    .unwrap();
    assert!(tree.recheck().is_err());
    assert!(inputs::Tree::capture(&stage.path).is_err());
}
#[test]
fn webext_public_pack_check_write_nothing_and_owned_archive_is_exact() {
    let root = root();
    let mut expected = root.clone();
    for part in ["tools", "bentoo-cli", ".cache", "webext-pack"] {
        expected.push(part)
    }
    let had_cache = expected.exists();
    let check = build(
        &root,
        &Options {
            check: true,
            workspace: None,
        },
    )
    .unwrap();
    assert!(check.problems.is_empty());
    assert!(check.output.is_none());
    assert_eq!(
        expected.exists(),
        had_cache,
        "--check created the output cache"
    );
    let name = format!(
        "test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let options = Options {
        check: false,
        workspace: Some(name),
    };
    let report = build(&root, &options).unwrap();
    let out = PathBuf::from(report.output.unwrap());
    assert!(out.starts_with(&expected));
    assert_eq!(report.archive["dosDate"], "2000-01-01");
    let zip_name = format!("bento-home-{}.zip", report.version.as_str().unwrap());
    let bytes = inputs::read(&out.join(&zip_name), 128 * 1024 * 1024).unwrap();
    let release: Value =
        serde_json::from_slice(&inputs::read(&out.join("tray-release.json"), 64 * 1024).unwrap())
            .unwrap();
    assert_eq!(release["sha256"], inputs::hash(&bytes));
    assert_eq!(
        release["url"],
        format!(
            "https://github.com/nyblnet/bento/releases/tag/tray-v{}",
            report.version.as_str().unwrap()
        )
    );
    let zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    assert_eq!(zip.len(), report.files.len());
    assert!(zip.file_names().all(|p| !p.starts_with("probe/")
        && p != "README.md"
        && p != "STORE.md"
        && !p.ends_with("VENDOR.json")));
    fs::write(out.join("third-party.txt"), b"keep").unwrap();
    assert!(build(&root, &options).is_err());
    assert_eq!(
        inputs::hash(inputs::read(&out.join(&zip_name), 128 * 1024 * 1024).unwrap()),
        inputs::hash(bytes)
    );
    assert_eq!(fs::read(out.join("third-party.txt")).unwrap(), b"keep");
}
fn driver(browser: &crate::browser::Browser, stage: &Path) -> crate::browser::Page {
    let file = stage.join("oracle.html");
    fs::write(
        &file,
        "<!doctype html><meta charset=utf-8><title>owned extension oracle</title>",
    )
    .unwrap();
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
        json!({"url":reqwest::Url::from_file_path(&file).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    page
}
#[test]
#[ignore = "requires native Chrome; whole unchanged original packer and independent DEFLATE decoding"]
fn webext_full_original_program_oracle_and_browser_decode() {
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let browser =
        crate::browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = driver(&browser, &stage.path);
    let valid = fixture();
    oracle::compare(&mut page, &valid, true).unwrap();
    oracle::compare(&mut page, &valid, false).unwrap();
    for n in 0..18 {
        let mut tree = fixture();
        match n {
            0 => {
                tree.all.push("private.txt".into());
            }
            1 => {
                tree.files.insert("icons/icon-16.png".into(), png(16, 2));
            }
            2 => {
                tree.files.insert("icons/icon-16.png".into(), png(32, 6));
            }
            3 => {
                tree.files.insert(
                    "icons/icon.svg".into(),
                    b"<svg><!-- --flag --></svg>".to_vec(),
                );
            }
            4 => {
                tree.files
                    .insert("icons/icon.svg".into(), b"<SVG></SVG>".to_vec());
            }
            5 => {
                tree.files
                    .insert("src/main.js".into(), b"const ink='#ffffff';".to_vec());
            }
            6 => edit_manifest(&mut tree, |m| m["manifest_version"] = json!(2)),
            7 => edit_manifest(&mut tree, |m| m["version"] = json!("0.0.1")),
            8 => edit_manifest(&mut tree, |m| m["icons"]["16"] = Value::Null),
            9 => edit_manifest(&mut tree, |m| {
                m["options_page"] = json!("src/missing.html?q=1#settings")
            }),
            10 => edit_manifest(&mut tree, |m| m["permissions"] = json!(["alarms"])),
            11 => edit_manifest(&mut tree, |m| m["default_locale"] = json!("missing")),
            12 => {
                tree.files.insert("_locales/en/messages.json".into(),json!({"appName":{"message":"bentoo/home"},"appDesc":{"message":"😀".repeat(67)}}).to_string().into_bytes());
            }
            13 => {
                tree.files
                    .insert("manifest.json".into(), b"{broken".to_vec());
            }
            14 => {
                tree.files
                    .insert("_locales/en/messages.json".into(), b"{broken".to_vec());
            }
            15 => {
                edit_manifest(&mut tree, |m| m["name"] = json!("__MSG_missing__"));
            }
            16 => {
                tree.files.insert("probe/extra-icon.png".into(), png(32, 6));
                tree.all.push("probe/extra-icon.png".into());
                edit_manifest(&mut tree, |m| {
                    m["icons"]["64"] = json!("probe/extra-icon.png")
                });
                tree = make_tree(tree.files);
            }
            _ => {
                tree.files.insert(
                    "_locales/en-US/messages.json".into(),
                    json!({"appDesc":{"message":"x".repeat(133)}})
                        .to_string()
                        .into_bytes(),
                );
                tree = make_tree(tree.files);
            }
        }
        oracle::compare(&mut page, &tree, true)
            .unwrap_or_else(|e| panic!("whole original refusal {n}: {e}"));
    }
    let actual = inputs::Tree::capture(&root()).unwrap();
    oracle::compare(&mut page, &actual, true).unwrap();
    oracle::compare(&mut page, &actual, false).unwrap();
    let validation = validate::validate(&actual).unwrap();
    use base64::{engine::general_purpose::STANDARD, Engine};
    let pairs=validation.payload.iter().map(|p|json!({"path":p,"compressed":STANDARD.encode(archive::deflate(actual.bytes(p).unwrap()).unwrap()),"sha256":inputs::hash(actual.bytes(p).unwrap())})).collect::<Vec<_>>();
    let source=format!("const pairs={};const denied=[];try{{let count=0;for(const p of pairs){{const b=Uint8Array.from(atob(p.compressed),c=>c.charCodeAt(0));const raw=await new Response(new Blob([b]).stream().pipeThrough(new DecompressionStream('deflate-raw'))).arrayBuffer();const sha=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',raw)),b=>b.toString(16).padStart(2,'0')).join('');if(sha!==p.sha256)throw Error('independent decoder SHA mismatch '+p.path);count++}}__homeSend({{ok:true,denied,count}})}}catch(e){{__homeSend({{ok:false,denied,error:String(e)}})}}",json!(pairs));
    let decoded = crate::home_web_build::bounded_worker(&mut page, &source).unwrap();
    assert_eq!(decoded["ok"], true, "{decoded}");
    assert_eq!(decoded["count"], validation.payload.len());
    actual.recheck().unwrap();
}
#[test]
#[ignore = "requires native Chromium supporting extension-loading flags; real ZIP payload in an isolated profile"]
fn webext_real_packaged_extension_loads_in_chrome() {
    let tree = inputs::Tree::capture(&root()).unwrap();
    let validation = validate::validate(&tree).unwrap();
    assert!(validation.problems.is_empty());
    let entries = validation
        .payload
        .iter()
        .map(|p| (p.as_str(), tree.bytes(p).unwrap()))
        .collect::<Vec<_>>();
    let bytes = archive::zip(&entries).unwrap();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let unpacked = stage.path.join("extension");
    crate::guestbook::private_dir(&unpacked).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(zip.len(), validation.payload.len());
    // The lengths are equal above, so the payload enumerates the whole archive.
    for (i, expected) in validation.payload.iter().enumerate() {
        use std::io::Read;
        let mut entry = zip.by_index(i).unwrap();
        let name = entry.name().to_string();
        assert_eq!(&name, expected);
        assert!(entry.enclosed_name().is_some());
        let mut content = vec![];
        entry.read_to_end(&mut content).unwrap();
        assert_eq!(
            inputs::hash(&content),
            inputs::hash(tree.bytes(&name).unwrap())
        );
        let mut path = unpacked.clone();
        for component in name.split('/') {
            path.push(component)
        }
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    assert!(!unpacked.join("probe").exists());
    assert!(!unpacked.join("README.md").exists());
    assert!(!unpacked
        .join("src/id/vendor/noble-hashes/VENDOR.json")
        .exists());
    let browser = crate::browser::Browser::launch_for_extension_checks(
        &"127.0.0.1:9".parse().unwrap(),
        Some(&unpacked),
    )
    .unwrap();
    let mut page = browser.page().unwrap();
    page.command("Page.enable", json!({})).unwrap();
    page.command("Runtime.enable", json!({})).unwrap();
    // Edge and Chrome for Testing retain extension-loading flags. System
    // branded Google Chrome removed them; no fake HTML fallback is accepted.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let id = loop {
        let targets = page.command("Target.getTargets", json!({})).unwrap();
        let workers = targets["targetInfos"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| {
                t["type"] == "service_worker"
                    && t["url"].as_str().is_some_and(|s| {
                        s.starts_with("chrome-extension://") && s.ends_with("/src/background.js")
                    })
            })
            .collect::<Vec<_>>();
        if workers.len() == 1 {
            break workers[0]["url"]
                .as_str()
                .unwrap()
                .split('/')
                .nth(2)
                .unwrap()
                .to_string();
        }
        assert!(std::time::Instant::now()<until,"the actual extension service worker did not load; use CHROME_PATH pointing to verified Chrome for Testing");
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    assert_eq!(id.len(), 32);
    for path in [
        "src/home.html",
        "src/panel.html",
        "src/consent.html?doc=x&host=example&model=m&nonce=n",
        "src/filegrant.html?path=/owned/deck.bento.html&token=t",
        "src/saveas.html?token=none",
    ] {
        page.command(
            "Page.navigate",
            json!({"url":format!("chrome-extension://{id}/{path}")}),
        )
        .unwrap();
        page.wait(&format!("location.href==={}&&document.readyState==='complete'&&document.body!==null&&document.documentElement.lang==='en'",json!(format!("chrome-extension://{id}/{path}"))))
            .unwrap();
        let state=page.evaluate("({id:chrome.runtime.id,text:document.body.innerText,title:document.title,untranslated:[...document.querySelectorAll('[data-i18n]')].filter(e=>!e.textContent.trim()&&!e.hidden&&!e.closest('[hidden]')).length})").unwrap();
        assert_eq!(state["id"], id);
        assert!(!state["text"].as_str().unwrap().contains("__MSG_"));
        assert_eq!(state["untranslated"], 0);
        assert!(
            !page
                .take_events()
                .iter()
                .any(|e| e["method"] == "Runtime.exceptionThrown"),
            "packaged extension page raised an exception: {path}"
        );
    }
    let targets = page.command("Target.getTargets", json!({})).unwrap();
    assert!(
        targets["targetInfos"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["type"] == "service_worker"
                && t["url"] == format!("chrome-extension://{id}/src/background.js")),
        "actual packaged background service worker did not start"
    );
    tree.recheck().unwrap();
}
