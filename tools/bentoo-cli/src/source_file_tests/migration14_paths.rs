// SPDX-License-Identifier: MIT
//! Narrow path representation contract for two complete original rig bodies.
//! The previous 69 adapters retain exactly their former source bytes.
use super::*;

fn parents(path: &Path, out: &mut BTreeSet<String>) -> io::Result<()> {
    let mut parent = path.parent();
    while let Some(directory) = parent {
        out.insert(
            directory
                .to_str()
                .ok_or_else(|| invalid("non-UTF8 source protocol directory"))?
                .to_string(),
        );
        parent = directory.parent();
    }
    Ok(())
}
fn append(
    source: String,
    directories: &[String],
    aliases: &[(String, String)],
) -> io::Result<String> {
    Ok(format!(
        "{source}\n;((approvedDirectories,approvedAliases)=>{{\n{}\n}})({},{});\n",
        include_str!("migration14_paths.js"),
        serde_json::to_string(directories).map_err(invalid)?,
        serde_json::to_string(aliases).map_err(invalid)?,
    ))
}
/// Registry-visible membership probe: only audience-embed carries the pinned
/// relative-path alias.
#[cfg(test)]
pub(super) fn relative_alias(rig: &Rig) -> bool {
    rig.name == "audience-embed"
}
pub(super) fn core(source: String, snapshot: &Snapshot, rig: &Rig) -> io::Result<String> {
    if !matches!(rig.name, "type-micro" | "spaces-model" | "audience-embed") {
        return Ok(source);
    }
    let mut directories = BTreeSet::new();
    // Every file was safe_path-checked (including entry/runtime inputs); every
    // directory below was enumerated through the existing no-link reader.
    for name in snapshot.files.keys() {
        parents(&host_path(&snapshot.root).join(name), &mut directories)?;
    }
    for name in snapshot.directories.keys() {
        let directory = host_path(&snapshot.root).join(name);
        directories.insert(directory.to_string_lossy().into_owned());
        parents(&directory, &mut directories)?;
    }
    let mut aliases = vec![];
    if rig.name == "type-micro" {
        // WHATWG URL.pathname stays percent-encoded and /C:/ on Windows.
        // Node explicitly documents that it is not fileURLToPath; we admit
        // only this original rig's captured three paths as a browser protocol.
        // https://nodejs.org/api/url.html#urlfileurltopathurl-options
        for name in rig.reads {
            let url = reqwest::Url::parse(&snapshot.file_url(name)?).map_err(invalid)?;
            aliases.push((
                url.path().to_string(),
                host_path(&snapshot.root)
                    .join(name)
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
        for name in snapshot.files.keys() {
            let url = reqwest::Url::parse(&snapshot.file_url(name)?).map_err(invalid)?;
            // Path::parent is platform-specific; URI pathname always uses /.
            let mut path = url.path();
            while let Some((parent, _)) = path.rsplit_once('/') {
                if parent.is_empty() {
                    break;
                }
                directories.insert(parent.to_string());
                path = parent;
            }
        }
    }
    if rig.name == "audience-embed" {
        // The original rig opens exactly one repo file by the bare relative
        // path Node resolves against its process.cwd(). Only this pinned
        // relative spelling is aliased to the captured entry; no wildcard,
        // no second path, and the read audit still names the same input.
        for name in rig.reads {
            aliases.push((
                name.to_string(),
                host_path(&snapshot.root)
                    .join(name)
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
    }
    append(
        source,
        &directories.into_iter().collect::<Vec<_>>(),
        &aliases,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn execute(
        tools: &deps::NativeDeps,
        browser: &Browser,
        windows: bool,
        body: &str,
        table: Value,
        directories: &[String],
        aliases: &[(String, String)],
    ) -> (Value, io::Result<()>) {
        let stage = frontend::Stage::new().unwrap();
        let capability = Capability::new(table).unwrap();
        let mut allowed = BTreeMap::new();
        write(
            &stage.path,
            "capabilities/core.mjs",
            &append(
                capability.adapter(windows, false).unwrap(),
                directories,
                aliases,
            )
            .unwrap(),
            &mut allowed,
        )
        .unwrap();
        write(
            &stage.path,
            "capabilities/fs.mjs",
            "export {readFileSync,existsSync,readdirSync} from './core.mjs';",
            &mut allowed,
        )
        .unwrap();
        write(
            &stage.path,
            "capabilities/path.mjs",
            "export {join,dirname} from './core.mjs';",
            &mut allowed,
        )
        .unwrap();
        write(
            &stage.path,
            "capabilities/url.mjs",
            "export {fileURLToPath} from './core.mjs';",
            &mut allowed,
        )
        .unwrap();
        let source = script_tests::source_entry(body, true, None).unwrap();
        let entry = write(&stage.path, "entry.mjs", &source, &mut allowed).unwrap();
        let bundled = bundle(&tools.esbuild, &stage.path, &entry, &allowed).unwrap();
        script_tests::execute_worker_with_terminal_audit(
            browser,
            &stage.path,
            &bundled,
            1,
            false,
            "UTC",
            script_tests::WorkerAudit {
                terminal_token: None,
                trusted_bootstrap: &capability.bootstrap,
                audit_token: Some(&capability.key),
                reviewed_skip_note: None,
            },
        )
        .unwrap()
    }
    #[test]
    fn previous_adapters_have_no_path_protocol_and_new_aliases_are_not_generic() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let snapshot = Snapshot::capture(&root, ["scripts/test-type-micro.ts".into()]).unwrap();
        for rig in registry::all().take(69) {
            assert_eq!(
                core("exact previous bytes".into(), &snapshot, rig).unwrap(),
                "exact previous bytes"
            );
        }
        let source = include_str!("migration14_paths.js");
        assert!(!source.contains("decodeURIComponent"));
        assert!(source.contains("table.get(key(target))"));
    }
    #[test]
    #[ignore = "requires native esbuild and Chrome; exact captured URL/dot/directory paths and sticky unknown/escape controls on both path platforms"]
    fn exact_captured_paths_admit_only_proven_directories_and_three_style_uri_aliases() {
        let tools = deps::prepare(&crate::default_root().unwrap()).unwrap();
        let browser = Browser::launch().unwrap();
        for windows in [false, true] {
            let (directory, file, branch, root, alias, url, separator) = if windows {
                (
                    r"C:\source fixtures",
                    r"C:\source fixtures\a #é.txt",
                    r"C:\source fixtures\branch",
                    r"C:\",
                    "/C:/source%20fixtures/a%20%23%C3%A9.txt",
                    "file:///C:/source%20fixtures/a%20%23%C3%A9.txt",
                    "\\",
                )
            } else {
                (
                    "/source fixtures",
                    "/source fixtures/a #é.txt",
                    "/source fixtures/branch",
                    "/",
                    "/source%20fixtures/a%20%23%C3%A9.txt",
                    "file:///source%20fixtures/a%20%23%C3%A9.txt",
                    "/",
                )
            };
            let pathname_directory = alias.rsplit_once('/').unwrap().0;
            let mut directories = vec![
                directory.to_string(),
                branch.to_string(),
                root.to_string(),
                pathname_directory.to_string(),
                format!("{pathname_directory}/branch"),
            ];
            if windows {
                directories.push("/C:".into());
            }
            let aliases = vec![(alias.to_string(), file.to_string())];
            let text = "\u{feff}captured #é\n";
            let file_hash = hash(text.as_bytes());
            let entries = json!([{"name":"a #é.txt","kind":"file"}]);
            let directory_hash = hash(serde_json::to_vec(&entries).unwrap());
            let table = json!({file:{"path":"fixture.txt","text":text,"bytes":text.len(),"sha256":file_hash},directory:{"path":"fixture","directory":true,"entries":entries,"sha256":directory_hash,"order_mode":if windows{"node-libuv-native-windows"}else{"node-libuv-strcmp-utf8"}}});
            let positive = format!(
                "import{{readFileSync,readdirSync,existsSync}}from'node:fs';let checks=0,failures=0;const ok=c=>{{checks++;if(!c)failures++}};ok(readFileSync({},'utf8')==={});ok(readFileSync(new URL({}),'utf8')==={});ok(readFileSync({},'utf8')==={});ok(readdirSync(new URL({})).join()==='a #é.txt');ok(existsSync({}));",
                json!(format!("{branch}{separator}..{separator}a #é.txt")),
                json!(text),
                json!(url),
                json!(text),
                json!(format!("{pathname_directory}/branch/../a%20%23%C3%A9.txt")),
                json!(text),
                json!(format!("{}/", url.rsplit_once('/').unwrap().0)),
                json!(format!("{directory}{separator}"))
            );
            let (result, verdict) = execute(
                &tools,
                &browser,
                windows,
                &positive,
                table.clone(),
                &directories,
                &aliases,
            );
            assert!(verdict.is_ok(), "{windows}: {result:#}\n{verdict:?}");
            assert_eq!(result["results"][0]["checks"], 5);
            let audits = result["fileAudits"].as_array().unwrap();
            assert_eq!(audits.len(), 5);
            for (index, event) in audits.iter().enumerate() {
                assert_eq!(event["seq"], index + 1);
                if index < 3 {
                    assert_eq!(event["op"], "read");
                    assert_eq!(event["path"], "fixture.txt");
                    assert_eq!(event["sha256"], file_hash);
                    assert_eq!(event["bytes"], text.len());
                }
            }
            let other_drive = if windows {
                r"D:\source fixtures\a #é.txt"
            } else {
                "/other/source fixtures/a #é.txt"
            };
            for attack in [
                format!(
                    "readFileSync({},'utf8')",
                    json!(format!(
                        "{directory}{separator}unknown{separator}..{separator}a #é.txt"
                    ))
                ),
                format!(
                    "readFileSync({},'utf8')",
                    json!(format!("{file}{separator}..{separator}a #é.txt"))
                ),
                format!(
                    "readFileSync({},'utf8')",
                    json!(format!("{file}{separator}"))
                ),
                format!(
                    "readFileSync({},'utf8')",
                    json!(format!("{file}{separator}."))
                ),
                format!("readFileSync({},'utf8')", json!(other_drive)),
                format!(
                    "readFileSync({},'utf8')",
                    json!(format!("{pathname_directory}/unknown.txt"))
                ),
                format!(
                    "readFileSync({},'utf8')",
                    json!(alias.replace("a%20%23%C3%A9.txt", "a%2f..%2ffile.txt"))
                ),
                format!(
                    "readFileSync({},'utf8')",
                    json!(format!("{directory}{separator}..{separator}outside.txt"))
                ),
                "readFileSync('a #é.txt','utf8')".into(),
                "readFileSync(new URL('file:///C:/unapproved.txt'),'utf8')".into(),
            ] {
                let body = format!(
                    "import{{readFileSync}}from'node:fs';let checks=1,failures=0;try{{{attack}}}catch{{}}"
                );
                let (result, verdict) = execute(
                    &tools,
                    &browser,
                    windows,
                    &body,
                    table.clone(),
                    &directories,
                    &aliases,
                );
                assert!(verdict.is_err(), "{windows}: {attack}: {result:#}");
                assert!(result["fileAudits"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|event| event["op"] == "denied"));
            }
        }
    }
}
