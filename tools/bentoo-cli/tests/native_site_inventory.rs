// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
#![allow(dead_code)]
#[path = "../src/browser.rs"]
mod browser;
#[path = "../src/deps.rs"]
mod deps;
#[path = "../src/pack.rs"]
mod pack;
#[path = "../src/runtime.rs"]
mod runtime;
#[path = "../src/site_inventory.rs"]
mod site_inventory;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::Digest;
use site_inventory::*;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}
struct Fixture {
    parent: PathBuf,
    path: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let path = parent.join(format!(
            "bentoo-site-inventory-test-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self { parent, path }
    }
    fn put(&self, name: &str, bytes: &[u8]) {
        let path = self.path.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fn repo(&self) -> PathBuf {
        self.put(AUTHORITY, &fs::read(root().join(AUTHORITY)).unwrap());
        self.path.clone()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if let Ok(resolved) = self.path.canonicalize() {
            if resolved == self.path
                && resolved.parent() == Some(self.parent.as_path())
                && resolved
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("bentoo-site-inventory-test-")
            {
                let _ = fs::remove_dir_all(&resolved);
            }
        }
    }
}

#[test]
fn exact_deletion_exclusions_duplicates_and_group_insertion_order_are_preserved() {
    let published = strings(&[
        "releases/z",
        "top",
        "releases/z",
        "guestbook.bento.html",
        "guestbook/index.html",
        "TOP",
        "x\\a",
        "x/a",
        "",
        "/rooted",
    ]);
    assert_eq!(
        planned_deletions(
            &published,
            &strings(&["top"]),
            &strings(&["guestbook", "x"])
        ),
        strings(&[
            "releases/z",
            "releases/z",
            "guestbook.bento.html",
            "TOP",
            "x\\a",
            "",
            "/rooted"
        ])
    );
    assert_eq!(
        group_deletions(&published),
        vec![
            ("releases".into(), 2),
            ("top".into(), 1),
            ("guestbook.bento.html".into(), 1),
            ("guestbook".into(), 1),
            ("TOP".into(), 1),
            ("x\\a".into(), 1),
            ("x".into(), 1),
            ("".into(), 2)
        ]
    );
    assert_eq!(
        planned_deletions(&strings(&["*", "*.html", "a.html"]), &[], &strings(&["*"])),
        strings(&["*.html", "a.html"])
    );
}
#[test]
fn original_pack_capture_fields_last_write_and_separator_collision_are_not_corrected() {
    let old = "releases/wrong-directory/packs/bento-slides-1.0.2-ko.pack.json";
    let same = "releases/different/packs/bento-slides-1.0.2-ko.pack.json";
    let newer = "releases/anything/packs/bento-slides-1.0.1-ko.pack.json";
    assert_eq!(
        superseded_packs(&strings(&[old, old]), &strings(&[newer])),
        strings(&[old, old])
    );
    assert!(superseded_packs(&strings(&[old]), &strings(&[newer, same])).is_empty());
    assert_eq!(
        superseded_packs(&strings(&[old]), &strings(&[same, newer])),
        strings(&[old])
    );
    let a = "releases/x/packs/bento-app\u{1f}x-1.0.0-ko.pack.json";
    let b = "releases/y/packs/bento-app-2.0.0-x\u{1f}ko.pack.json";
    assert_eq!(
        superseded_packs(&strings(&[a]), &strings(&[b])),
        strings(&[a])
    );
    assert!(superseded_packs(
        &strings(&["releases/x/packs/bento-app-١.0.0-ko.pack.json"]),
        &strings(&["releases/x/packs/bento-app-2.0.0-ko.pack.json"])
    )
    .is_empty());
    assert!(superseded_packs(
        &strings(&[old]),
        &strings(&["releases/x/packs/bento-slides-2.0.0-ko\n.pack.json"])
    )
    .is_empty());
}
#[test]
fn real_walk_and_snapshots_keep_every_unknown_name_skip_exact_git_and_hash_binary_bytes() {
    let f = Fixture::new();
    for (name, bytes) in [
        ("a.txt", &b"a"[..]),
        ("sub/b.txt", &[0, 0xff, 1][..]),
        ("sub/deep/c.txt", &b"c"[..]),
        (".unknown", &b"visible"[..]),
        (".git/HEAD", &b"never inventoried"[..]),
        ("sub/.git/config", &b"not read"[..]),
    ] {
        f.put(name, bytes);
    }
    fs::create_dir(f.path.join("empty")).unwrap();
    let snapshot = Snapshot::capture(&f.path).unwrap();
    snapshot.verify().unwrap();
    assert_eq!(walk(&f.path).unwrap(), snapshot.paths());
    let mut found = snapshot.paths();
    found.sort();
    let expected: Vec<String> = [".unknown", "a.txt", "sub/b.txt", "sub/deep/c.txt"]
        .iter()
        .map(|name| {
            Path::new(name)
                .components()
                .collect::<PathBuf>()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(found, expected);
    assert!(snapshot.files.iter().any(|file| file.path
        == Path::new("sub/b.txt")
            .components()
            .collect::<PathBuf>()
            .to_string_lossy()
        && file.bytes == 3));
    let serialized = serde_json::to_string(&snapshot.files).unwrap();
    assert!(!serialized.contains("never inventoried"));
    f.put("sub/b.txt", b"changed");
    assert!(snapshot.verify().is_err());
}
#[test]
fn stable_snapshot_refuses_added_removed_and_same_byte_replaced_files() {
    let f = Fixture::new();
    f.put("a.txt", b"same");
    let first = Snapshot::capture(&f.path).unwrap();
    f.put("new.txt", b"new");
    assert!(first.verify().is_err());
    fs::remove_file(f.path.join("new.txt")).unwrap();
    let current = Snapshot::capture(&f.path).unwrap();
    fs::rename(f.path.join("a.txt"), f.path.join("old.txt")).unwrap();
    f.put("a.txt", b"same");
    fs::remove_file(f.path.join("old.txt")).unwrap();
    assert!(current.verify().is_err());
    let current = Snapshot::capture(&f.path).unwrap();
    fs::remove_file(f.path.join("a.txt")).unwrap();
    assert!(current.verify().is_err());
}
#[test]
fn links_ancestors_escapes_git_roots_and_nonregular_inputs_are_refused() {
    let f = Fixture::new();
    f.put("real/a", b"original");
    let alias = f.path.join("alias");
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(f.path.join("real"), &alias).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(f.path.join("real"), &alias).unwrap();
    assert!(Snapshot::capture(&f.path).is_err());
    assert!(Snapshot::capture(&alias).is_err());
    #[cfg(windows)]
    fs::remove_dir(&alias).unwrap();
    #[cfg(unix)]
    fs::remove_file(&alias).unwrap();
    assert_eq!(fs::read(f.path.join("real/a")).unwrap(), b"original");
    // PathBuf::push itself normalizes dot segments for Windows verbatim paths;
    // construct the raw input so this control actually reaches the validator.
    let sep = std::path::MAIN_SEPARATOR;
    let raw = PathBuf::from(format!("{}{sep}real{sep}..{sep}real", f.path.display()));
    assert!(Snapshot::capture(&raw).is_err());
    fs::create_dir(f.path.join(".git")).unwrap();
    assert!(Snapshot::capture(&f.path.join(".git")).is_err());
    // The exact .git name is not stat'ed, even if it is a dangling link.
    fs::remove_dir(f.path.join(".git")).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_file("missing-target", f.path.join(".git")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("missing-target", f.path.join(".git")).unwrap();
    Snapshot::capture(&f.path).unwrap().verify().unwrap();
    #[cfg(unix)]
    {
        let _socket = std::os::unix::net::UnixListener::bind(f.path.join("socket")).unwrap();
        assert!(Snapshot::capture(&f.path).is_err());
    }
}
#[test]
fn bad_unicode_names_are_refused_without_lossy_path_conversion() {
    let f = Fixture::new();
    #[cfg(unix)]
    let name = {
        use std::os::unix::ffi::OsStringExt;
        std::ffi::OsString::from_vec(vec![0xff])
    };
    #[cfg(windows)]
    let name = {
        use std::os::windows::ffi::OsStringExt;
        std::ffi::OsString::from_wide(&[0xd800])
    };
    #[cfg(any(unix, windows))]
    {
        fs::write(f.path.join(name), b"raw").unwrap();
        assert!(Snapshot::capture(&f.path).is_err());
    }
}
#[test]
fn inventory_report_is_read_only_complete_and_never_release_credit() {
    let f = Fixture::new();
    let repo = f.repo();
    f.put("staged/a.html", b"new");
    f.put("published/a.html", b"old");
    f.put("published/other/index.html", b"keep me");
    let options = Options {
        staged: Some(f.path.join("staged")),
        published: Some(f.path.join("published")),
        excluded: strings(&["other"]),
        json: true,
    };
    let staged = Snapshot::capture(options.staged.as_ref().unwrap()).unwrap();
    let published = Snapshot::capture(options.published.as_ref().unwrap()).unwrap();
    let report = inspect(&repo, &options).unwrap();
    assert!(report.read_only && report.inventory_complete);
    assert!(!report.is_release_gate && !report.release_eligible);
    assert_eq!(report.staged.files.len(), 1);
    assert_eq!(report.published.files.len(), 2);
    #[cfg(target_os = "linux")]
    assert!(report.deletions.is_empty());
    #[cfg(windows)]
    assert_eq!(report.deletions, strings(&["other\\index.html"]));
    staged.verify().unwrap();
    published.verify().unwrap();
    assert_eq!(
        fs::read(f.path.join("published/other/index.html")).unwrap(),
        b"keep me"
    );
    run(
        &strings(&[
            "site-inventory",
            "--staged",
            "staged",
            "--published",
            "published",
            "--exclude",
            "other",
            "--exclude",
            "other",
            "--json",
        ]),
        &repo,
    )
    .unwrap();
    staged.verify().unwrap();
    published.verify().unwrap();
}
#[test]
fn complete_authority_pin_and_fail_closed_cli_arguments_never_heal_inputs() {
    let f = Fixture::new();
    let repo = f.repo();
    check_authority(&repo).unwrap();
    let source = fs::read_to_string(repo.join(AUTHORITY)).unwrap();
    fs::write(
        repo.join(AUTHORITY),
        source.replace("\r\n", "\n").replace('\n', "\r\n"),
    )
    .unwrap();
    check_authority(&repo).unwrap();
    fs::write(repo.join(AUTHORITY), format!("{source}\n// drift")).unwrap();
    let before = fs::read(repo.join(AUTHORITY)).unwrap();
    assert!(check_authority(&repo).is_err());
    for args in [
        vec!["site-inventory"],
        vec!["site-inventory", "--delete"],
        vec!["site-inventory", "--staged", "a", "--staged", "b"],
        vec!["site-inventory", "--json", "--json"],
        vec!["site-inventory", "--exclude", "../x"],
        vec!["site-inventory", "--published"],
        vec!["site-inventory", "--allow-deletions"],
    ] {
        assert!(run(&strings(&args), &repo).is_err(), "{args:?}");
    }
    assert_eq!(fs::read(repo.join(AUTHORITY)).unwrap(), before);
    assert!(!repo.join("a").exists());
    assert!(!repo.join("b").exists());
}

#[derive(Serialize)]
struct Case {
    published: Vec<String>,
    staged: Vec<String>,
    excluded: Vec<String>,
}
fn cases() -> Vec<Case> {
    let paths = [
        "index.html",
        "top",
        "TOP",
        "guestbook/index.html",
        "guestbook.bento.html",
        "releases/wrong/packs/bento-app-1.0.0-ko.pack.json",
        "releases/other/packs/bento-app-2.0.0-ko.pack.json",
        "releases/x/packs/bento-app-1.2.3-1.0.0-ko.pack.json",
        "releases/x/packs/bento-app-１.0.0-ko.pack.json",
        "releases/x/packs/bento-app-1.0.0-ko\n.pack.json",
        "releases/x/packs/bento-app-1.0.0-ko.pack.json\n",
        "releases/x/packs/bento-app-1.0.0-ko.pack.json\r",
        "releases/x/packs/bento-app-1.0.0-ko\u{2028}.pack.json",
        "releases/a\nb/packs/bento-app-1.0.0-ko.pack.json",
        "releases/x/packs/bento-app\u{1f}x-1.0.0-ko.pack.json",
        "releases/x/packs/bento-app-2.0.0-x\u{1f}ko.pack.json",
        "releases\\x\\packs\\bento-app-1.0.0-ko.pack.json",
        "",
        "/leading",
        "é/😀",
        "*",
        "a//b",
    ];
    let mut out = vec![];
    for ending in ["\n", "\r", "\r\n", "\u{2028}", "\u{2029}"] {
        out.push(Case {
            published: vec![format!(
                "releases/x/packs/bento-app-1.0.0-ko.pack.json{ending}"
            )],
            staged: strings(&["releases/y/packs/bento-app-2.0.0-ko.pack.json"]),
            excluded: vec![],
        });
        out.push(Case {
            published: strings(&["releases/x/packs/bento-app-1.0.0-ko.pack.json"]),
            staged: vec![format!(
                "releases/y/packs/bento-app-2.0.0-ko{ending}.pack.json"
            )],
            excluded: vec![],
        });
    }
    out.push(Case {
        published: strings(&["releases/a/packs/bento-app-1.2.3-1.0.0-ko.pack.json"]),
        staged: strings(&["releases/b/packs/bento-app-1.2.3-2.0.0-ko.pack.json"]),
        excluded: vec![],
    });
    let mut state = 0x7120_37a5u32;
    for index in 0..700 {
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as usize
        };
        let published = (0..(1 + index % 13))
            .map(|_| paths[next() % paths.len()].to_string())
            .collect();
        let staged = (0..(index % 11))
            .map(|_| paths[next() % paths.len()].to_string())
            .collect();
        let choices = [
            ".git",
            "guestbook",
            "releases",
            "TOP",
            "x",
            "",
            "*",
            "é",
            "a/",
            "releases\\x",
        ];
        let excluded = (0..index % 4)
            .map(|_| choices[next() % choices.len()].to_string())
            .collect();
        out.push(Case {
            published,
            staged,
            excluded,
        });
    }
    out
}

fn actual_facts(path: &Path) -> BTreeMap<String, Vec<Value>> {
    fn visit(path: &Path, out: &mut BTreeMap<String, Vec<Value>>) {
        let rows = fs::read_dir(path)
            .unwrap()
            .map(|entry| entry.unwrap())
            .collect::<Vec<_>>();
        #[cfg(target_os = "linux")]
        let rows = {
            let mut rows = rows;
            rows.sort_by(|a, b| {
                a.file_name()
                    .as_encoded_bytes()
                    .cmp(b.file_name().as_encoded_bytes())
            });
            rows
        };
        let mut entries = vec![];
        let mut children = vec![];
        for row in rows {
            let name = row.file_name().into_string().unwrap();
            let kind = if name == ".git" {
                "git"
            } else if row.file_type().unwrap().is_dir() {
                children.push(row.path());
                "directory"
            } else {
                "file"
            };
            entries.push(json!({"name":name,"kind":kind}));
        }
        out.insert(path.to_str().unwrap().into(), entries);
        for child in children {
            visit(&child, out)
        }
    }
    let mut out = BTreeMap::new();
    visit(path, &mut out);
    out
}
fn url(path: &Path) -> String {
    reqwest::Url::from_file_path(path).unwrap().to_string()
}
fn module_page(f: &Fixture, tree: &Path, extra: bool) -> (browser::Browser, browser::Page) {
    let facts = actual_facts(tree);
    let mut joins = BTreeMap::new();
    let mut parents = BTreeMap::new();
    for (dir, entries) in &facts {
        for entry in entries {
            let child = Path::new(dir).join(entry["name"].as_str().unwrap());
            joins.insert(
                serde_json::to_string(&[dir.as_str(), entry["name"].as_str().unwrap()]).unwrap(),
                child.to_str().unwrap().to_string(),
            );
            parents.insert(
                child.to_str().unwrap().to_string(),
                Path::new(dir).to_str().unwrap().to_string(),
            );
        }
    }
    if extra {
        joins.insert(
            serde_json::to_string(&[f.path.to_str().unwrap(), "bento-gate-4242"]).unwrap(),
            tree.to_str().unwrap().into(),
        );
        for relative in ["a.txt", "sub/b.txt", ".git/HEAD", "sub/deep/c.txt"] {
            let child = tree.join(Path::new(relative).components().collect::<PathBuf>());
            joins.insert(
                serde_json::to_string(&[tree.to_str().unwrap(), relative]).unwrap(),
                child.to_str().unwrap().into(),
            );
            parents.insert(
                child.to_str().unwrap().into(),
                child.parent().unwrap().to_str().unwrap().into(),
            );
        }
    }
    fs::write(f.path.join("context.mjs"),format!(r#"export const facts={},joins={},parents={};export const denied=[],reads=[],operations=[];export function deny(message){{denied.push(message);throw Error('unapproved oracle fixture capability: '+message)}}"#,json!(facts),json!(joins),json!(parents))).unwrap();
    let writes: Vec<Value> = ["a.txt", "sub/b.txt", ".git/HEAD", "sub/deep/c.txt"]
        .iter()
        .map(|relative| {
            let path = tree.join(Path::new(relative).components().collect::<PathBuf>());
            json!({"path":path,"parent":path.parent().unwrap()})
        })
        .collect();
    fs::write(f.path.join("fs.mjs"),format!(r#"import {{facts,reads,operations,denied,deny}} from './context.mjs';const writes={},fixture={},extra={extra};let at=0;
export function readdirSync(path,options){{if(arguments.length!==2||!options||Object.keys(options).join(',')!=='withFileTypes'||options.withFileTypes!==true||!Object.hasOwn(facts,path))return deny('readdir');if(extra&&at!==8)return deny('fixture walk before complete native preparation');reads.push(path);return facts[path].map(row=>({{name:row.name,isDirectory(){{if(row.kind==='git')return deny('Git metadata inspected');return row.kind==='directory'}}}}))}}
export function mkdirSync(path,options){{const expected=writes[Math.floor(at/2)];if(!extra||at%2!==0||!expected||path!==expected.parent||JSON.stringify(options)!=='{{"recursive":true}}')return deny('mkdir');operations.push(['mkdir',path]);at++}}
export function writeFileSync(path,value){{const expected=writes[Math.floor(at/2)];if(!extra||at%2!==1||!expected||path!==expected.path||value!=='x')return deny('write');operations.push(['write',path]);at++}}
export function rmSync(path,options){{if(!extra||at!==8||path!==fixture||JSON.stringify(options)!=='{{"recursive":true,"force":true}}')return deny('rm');operations.push(['rm',path]);at++}}
export function reset(){{at=0;reads.length=0;operations.length=0;denied.length=0}}
"#,json!(writes),json!(tree))).unwrap();
    fs::write(f.path.join("path.mjs"),r#"import {joins,parents,deny} from './context.mjs';export function join(...parts){const key=JSON.stringify(parts);if(!Object.hasOwn(joins,key))return deny('join');return joins[key]}export function dirname(path){if(arguments.length!==1||!Object.hasOwn(parents,path))return deny('dirname');return parents[path]}"#).unwrap();
    fs::write(
        f.path.join("os.mjs"),
        format!("export const tmpdir=()=>{};", json!(f.path)),
    )
    .unwrap();
    fs::write(
        f.path.join("original.mjs"),
        fs::read(root().join(AUTHORITY)).unwrap(),
    )
    .unwrap();
    let imports = json!({"imports":{"node:fs":url(&f.path.join("fs.mjs")),"node:path":url(&f.path.join("path.mjs")),"node:os":url(&f.path.join("os.mjs"))}});
    let closing = concat!("</scr", "ipt>");
    let html = f.path.join("oracle.html");
    fs::write(&html,format!("<!doctype html><meta charset=utf-8><title>read-only inventory oracle</title><script type=\"importmap\">{imports}{closing}")).unwrap();
    let browser = browser::Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = browser.page().unwrap();
    page.command("Runtime.enable", json!({})).unwrap();
    page.command("Network.enable", json!({})).unwrap();
    page.command(
        "Fetch.enable",
        json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"}]}),
    )
    .unwrap();
    page.command("Page.navigate", json!({"url":url(&html)}))
        .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    assert_eq!(page.evaluate(&format!("import({}).then(async module=>{{window.inventoryOracle=module;window.inventoryContext=await import({});window.inventoryFS=await import({});return true}})",json!(url(&f.path.join("original.mjs"))),json!(url(&f.path.join("context.mjs"))),json!(url(&f.path.join("fs.mjs"))))).unwrap(),true);
    (browser, page)
}
fn no_network(page: &mut browser::Page) {
    for event in page.take_events() {
        assert_ne!(event["method"], "Fetch.requestPaused", "{event}");
        assert_ne!(event["method"], "Runtime.exceptionThrown", "{event}");
    }
}
#[test]
#[ignore = "requires native Chrome; complete original site-inventory module and actual filesystem facts are the independent oracle"]
fn chrome_complete_original_module_matches_literal_algorithms_and_real_native_walk() {
    check_authority(&root()).unwrap();
    let f = Fixture::new();
    f.put("tree/a.txt", b"a");
    f.put("tree/sub/b.txt", b"b");
    f.put("tree/.unknown", b"visible");
    f.put("tree/.git/HEAD", b"not read");
    f.put("tree/sub/.git/config", b"not read");
    let tree = f.path.join("tree");
    let snapshot = Snapshot::capture(&tree).unwrap();
    let (browser, mut page) = module_page(&f, &tree, false);
    let cases = cases();
    let expected:Vec<Value>=cases.iter().map(|case|json!({"planned":planned_deletions(&case.published,&case.staged,&case.excluded),"superseded":superseded_packs(&case.published,&case.staged),"groups":group_deletions(&case.published)})).collect();
    let actual=page.evaluate(&format!("({}).map(c=>({{planned:inventoryOracle.plannedDeletions(c.published,c.staged,c.excluded),superseded:inventoryOracle.supersededPacks(c.published,c.staged),groups:inventoryOracle.groupDeletions(c.published)}}))",json!(cases))).unwrap();
    let rows = actual.as_array().unwrap();
    assert_eq!(rows.len(), expected.len());
    for (at, (actual, expected)) in rows.iter().zip(expected.iter()).enumerate() {
        assert_eq!(actual, expected, "original algorithm case {at}");
    }
    assert_eq!(
        page.evaluate(&format!("inventoryOracle.walk({})", json!(tree)))
            .unwrap(),
        json!(snapshot.paths())
    );
    assert_eq!(page.evaluate("inventoryContext.denied").unwrap(), json!([]));
    no_network(&mut page);
    snapshot.verify().unwrap();
    page.command("Page.close", json!({})).unwrap();
    drop(browser);
}

fn original_rig_source() -> String {
    let source = fs::read_to_string(root().join("scripts/test-publish-gate.mjs")).unwrap();
    let normalized = source.replace("\r\n", "\n");
    assert_eq!(
        format!("{:x}", sha2::Sha256::digest(normalized.as_bytes())),
        "42d7c9612ed908070b54c31ded28dd4662e15ab22652d6c6ccea15714a1901f4",
        "review the entire original rig before changing its fixed pin"
    );
    // Only the hashbang and a driver getter change in the owned entry. Every
    // original assertion, fixture operation and terminal failure exit remains.
    let body = normalized.strip_prefix("#!/usr/bin/env node\n").unwrap();
    format!("globalThis.__inventoryCapture=()=>({{checks,failures}});\n{body}")
}
fn native_call(call: &Value) -> Value {
    let args = call["args"].as_array().unwrap();
    let array = |at: usize| -> Vec<String> { serde_json::from_value(args[at].clone()).unwrap() };
    match call["name"].as_str().unwrap() {
        "plannedDeletions" => json!(planned_deletions(
            &array(0),
            &array(1),
            &if args.len() == 3 { array(2) } else { vec![] }
        )),
        "supersededPacks" => json!(superseded_packs(&array(0), &array(1))),
        "groupDeletions" => json!(group_deletions(&array(0))),
        "walk" => {
            assert_eq!(args.len(), 1);
            json!(walk(Path::new(args[0].as_str().unwrap())).unwrap())
        }
        unknown => panic!("unreviewed original rig call {unknown}"),
    }
}
#[test]
#[ignore = "requires native Chrome; executes all 19 unchanged original assertions against original and Rust results, preserving the Windows walk failure"]
fn chrome_complete_original_publish_gate_rig_keeps_all_assertions_and_platform_differences() {
    check_authority(&root()).unwrap();
    let f = Fixture::new();
    let tree = f.path.join("bento-gate-4242");
    // These are the original four REAL fixture writes, performed natively.
    // Browser fs bindings only validate their exact setup/teardown journal;
    // they cannot write, delete, stat Git, or address any other host path.
    for name in ["a.txt", "sub/b.txt", ".git/HEAD", "sub/deep/c.txt"] {
        let path = tree.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }
    let snapshot = Snapshot::capture(&tree).unwrap();
    let (browser, mut page) = module_page(&f, &tree, true);
    fs::write(f.path.join("site-inventory.mjs"),r#"import * as original from './original.mjs';
function call(name,args){if(globalThis.__inventoryNative){const at=globalThis.__inventoryNativeAt++;const row=globalThis.__inventoryNative[at];if(!row||row.name!==name||JSON.stringify(row.args)!==JSON.stringify(args))throw Error('unknown original native call');return structuredClone(row.result)}const result=original[name](...args);globalThis.__inventoryCalls.push({name,args:structuredClone(args),result:structuredClone(result)});return result}
export const plannedDeletions=(...args)=>call('plannedDeletions',args),supersededPacks=(...args)=>call('supersededPacks',args),groupDeletions=(...args)=>call('groupDeletions',args),walk=(...args)=>call('walk',args);
"#).unwrap();
    let source = original_rig_source();
    fs::write(f.path.join("rig-original.mjs"), &source).unwrap();
    fs::write(f.path.join("rig-native.mjs"), &source).unwrap();
    assert_eq!(page.evaluate("(()=>{window.__inventoryCalls=[];window.__inventoryNative=null;window.__inventoryExit=null;Object.defineProperty(globalThis,'process',{value:Object.freeze({pid:4242,exit(code){window.__inventoryExit=code;throw Error('original rig failure exit')}})});return true})()").unwrap(),true);
    let original_success = page
        .evaluate(&format!(
            "import({}).then(()=>true,()=>false)",
            json!(url(&f.path.join("rig-original.mjs")))
        ))
        .unwrap();
    let original=page.evaluate("({counters:__inventoryCapture(),exit:__inventoryExit,calls:__inventoryCalls,journal:inventoryContext.operations,denied:inventoryContext.denied})").unwrap();
    let expected_failures = usize::from(cfg!(windows));
    assert_eq!(
        original["counters"],
        json!({"checks":19,"failures":expected_failures})
    );
    assert_eq!(original_success, json!(!cfg!(windows)));
    assert_eq!(
        original["exit"],
        if cfg!(windows) { json!(1) } else { Value::Null }
    );
    assert_eq!(original["denied"], json!([]));
    assert_eq!(original["journal"].as_array().unwrap().len(), 9);
    let calls = original["calls"].as_array().unwrap();
    let mut native = vec![];
    for call in calls {
        let result = native_call(call);
        assert_eq!(result, call["result"], "original call: {call}");
        native.push(json!({"name":call["name"],"args":call["args"],"result":result}));
    }
    assert_eq!(page.evaluate(&format!("(()=>{{window.__inventoryNative={};window.__inventoryNativeAt=0;window.__inventoryExit=null;inventoryFS.reset();return true}})()",json!(native))).unwrap(),true);
    let native_success = page
        .evaluate(&format!(
            "import({}).then(()=>true,()=>false)",
            json!(url(&f.path.join("rig-native.mjs")))
        ))
        .unwrap();
    let actual=page.evaluate("({counters:__inventoryCapture(),exit:__inventoryExit,calls:__inventoryNativeAt,journal:inventoryContext.operations,denied:inventoryContext.denied})").unwrap();
    assert_eq!(actual["counters"], original["counters"]);
    assert_eq!(actual["exit"], original["exit"]);
    assert_eq!(native_success, original_success);
    assert_eq!(actual["calls"], native.len());
    assert_eq!(actual["journal"], original["journal"]);
    assert_eq!(actual["denied"], json!([]));
    eprintln!("original publish-gate assertions: 19; failures: {expected_failures}; original native separator behavior preserved, no release credit");
    snapshot.verify().unwrap();
    no_network(&mut page);
    page.command("Page.close", json!({})).unwrap();
    drop(browser);
}
