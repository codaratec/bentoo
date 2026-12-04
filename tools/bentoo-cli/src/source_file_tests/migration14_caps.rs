// SPDX-License-Identifier: MIT
//! A per-entry namespace shape over the same existing read-only operations.
//! Old entries retain byte-identical module text and named exports.
#[cfg(test)]
use super::*;
pub(super) fn core(source: String, default_namespace: bool) -> String {
    if default_namespace {
        format!("{source}\n{}", include_str!("migration14_caps.js"))
    } else {
        source
    }
}
pub(super) fn fs_exports(default_namespace: bool) -> &'static str {
    if default_namespace {
        "readFileSync, existsSync, readdirSync, readonlyFsDefault as default"
    } else {
        "readFileSync, existsSync, readdirSync"
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_namespace_does_not_change_any_previous_core_or_export_shape() {
        let text = "original reviewed core".to_string();
        assert_eq!(core(text.clone(), false), text);
        assert_eq!(fs_exports(false), "readFileSync, existsSync, readdirSync");
        for rig in registry::all().take(69) {
            assert!(!registry::default_fs_namespace(rig));
        }
    }
    #[test]
    #[ignore = "requires native esbuild and Chrome; positive default namespace and caught unknown property/write/reflection controls"]
    fn default_fs_namespace_only_exposes_real_bounded_reads_and_sticky_refusals() {
        let root = crate::default_root().unwrap();
        let tools = deps::prepare(&root).unwrap();
        let browser = Browser::launch().unwrap();
        let input =
            crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let git = std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into());
        assert!(Command::new(git)
            .arg("-C")
            .arg(&input.path)
            .args(["init", "--quiet"])
            .status()
            .unwrap()
            .success());
        fs::write(input.path.join("fixture.txt"), b"read-only\n").unwrap();
        let snapshot = Snapshot::capture(&input.path, ["fixture.txt".into()]).unwrap();
        let path = host_path(&snapshot.root)
            .join("fixture.txt")
            .to_string_lossy()
            .into_owned();
        for action in [
            None,
            Some("ns.writeFileSync(path,'changed')"),
            Some("ns.statSync(path)"),
            Some("ns.constructor"),
            Some("'constructor' in ns"),
            Some("ns.readFileSync=()=>''"),
            Some("delete ns.readFileSync"),
            Some("Object.getOwnPropertyDescriptor(ns,'readFileSync')"),
            Some("Object.setPrototypeOf(ns,{})"),
            Some("Object.isExtensible(ns)"),
            Some("Reflect.preventExtensions(ns)"),
            Some("Object.preventExtensions(ns)"),
        ] {
            let stage =
                crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap())
                    .unwrap();
            let capability =
                Capability::new(snapshot.table(&["fixture.txt"], &[]).unwrap()).unwrap();
            let mut allowed = BTreeMap::new();
            write(
                &stage.path,
                "capabilities/core.mjs",
                &core(capability.adapter(cfg!(windows)).unwrap(), true),
                &mut allowed,
            )
            .unwrap();
            write(
                &stage.path,
                "capabilities/fs.mjs",
                &format!("export{{{}}}from './core.mjs';", fs_exports(true)),
                &mut allowed,
            )
            .unwrap();
            let body=format!("import ns,{{readFileSync as named}}from 'node:fs';const path={};let checks=1,failures=0;if(ns.readFileSync!==named||ns.readFileSync(path,'utf8')!=='read-only\\n')failures++;try{{{}}}catch{{}}",json!(path),action.unwrap_or(""));
            let source = script_tests::source_entry(&body, true, None).unwrap();
            let entry = write(&stage.path, "entry.mjs", &source, &mut allowed).unwrap();
            let bundled = bundle(&tools.esbuild, &stage.path, &entry, &allowed).unwrap();
            let (result, verdict) = script_tests::execute_worker_with_terminal_audit(
                &browser,
                &stage.path,
                &bundled,
                1,
                false,
                "UTC",
                script_tests::WorkerAudit {
                    terminal_token: None,
                    trusted_bootstrap: &capability.bootstrap,
                    audit_token: Some(&capability.key),
                },
            )
            .unwrap();
            assert_eq!(
                verdict.is_ok(),
                action.is_none(),
                "{action:?}: {result:#}\n{verdict:?}"
            );
            let audit = validate_audits(&result, &snapshot, &["fixture.txt"], &[]);
            assert_eq!(audit.is_ok(), action.is_none(), "{action:?}: {result:#}");
            assert!(!serde_json::to_string(&result)
                .unwrap()
                .contains(&capability.key));
        }
        snapshot.verify().unwrap();
        assert_eq!(
            fs::read(input.path.join("fixture.txt")).unwrap(),
            b"read-only\n"
        );
    }
}
