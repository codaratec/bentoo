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
/// Exact-pin acknowledgement of an imported `writeFileSync` binding that the
/// reviewed execution never calls (its `--update` branch requires a CLI flag
/// the reviewed run never supplies). The bound symbol always denies.
pub(super) fn fs_exports_for(rig: &super::registry::Rig) -> &'static str {
    if rig.pin == "8c29f46520441a93c608071d5976f619a505a4e3d43cf392a4eddf37ad160a18" {
        "readFileSync, existsSync, readdirSync, writeFileSyncDenied as writeFileSync"
    } else if rig.pin == "1bf8a82393f4dd63ed73cbf5ceac5a2fb4bd69096e4afa93ba5dd0bef0b933c5" {
        // The identity contract sweep classifies every captured entry with the
        // bounded statSync before reading the reviewed source extensions.
        "readFileSync, existsSync, readdirSync, statSync"
    } else if rig.pin == "42d7c9612ed908070b54c31ded28dd4662e15ab22652d6c6ccea15714a1901f4" {
        // The publish-gate rig builds its published-tree fixture in the
        // bounded virtual temp filesystem.
        "readFileSync, existsSync, readdirSync, mkdirSync, writeFileSync, rmSync"
    } else if rig.pin == "ead3ff6f60d788ed10247206cab39ff4f1907bbc2a52753856f846de6a243ca9" {
        // The People tiers rig writes pinned vouchstate copies into the
        // bounded virtual temp filesystem and imports each fresh.
        "readFileSync, writeFileSync, mkdtempSync, realpathSync, rmSync"
    } else if rig.pin == "d1752951907fc1940c32d9a4a56ee194f96b27058af3c32030f89c4ce4e13ffd" {
        // The disk-change rig writes pinned save.ts copies into the bounded
        // virtual temp filesystem and imports each fresh.
        "readFileSync, writeFileSync, mkdtempSync, rmSync"
    } else if rig.pin == "096e613d409e66893322b2b91eab82fc43cbd1886511f1c879f4a65d6e5b2d33" {
        // The offline policy rig lists the repo root, classifies entries with
        // the bounded statSync, and reads app source files.
        "readFileSync, readdirSync, statSync"
    } else {
        fs_exports(super::registry::default_fs_namespace(rig))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires native esbuild and Chrome; scoped reuse of the existing UTF-8 byte bridge and caught unsupported encoding"]
    fn spaces_model_reuses_the_existing_byte_bridge_without_enabling_other_rigs() {
        let root = crate::default_root().unwrap();
        let tools = deps::prepare(&root).unwrap();
        let browser = Browser::launch().unwrap();
        let model = registry::all()
            .find(|rig| rig.name == "spaces-model")
            .unwrap();
        let micro = registry::all()
            .find(|rig| rig.name == "type-micro")
            .unwrap();
        let text = "Aé😀\u{feff}";
        // Rust UTF-8 bytes independently distinguish code units/code points.
        let body = format!(
            "if(Buffer.byteLength({})!=={})failures++;",
            json!(text),
            text.len()
        );
        for (enabled, action, success) in [
            (registry::utf8_buffer(model), body.as_str(), true),
            (registry::utf8_buffer(micro), body.as_str(), false),
            (
                registry::utf8_buffer(model),
                "try{Buffer.byteLength('é','latin1')}catch{}",
                false,
            ),
            (
                registry::utf8_buffer(model),
                "try{Buffer.alloc(4)}catch{}",
                false,
            ),
        ] {
            let stage = frontend::Stage::new().unwrap();
            let capability = Capability::new(json!({})).unwrap();
            let mut allowed = BTreeMap::new();
            let source = script_tests::source_entry(
                &format!("let checks=1,failures=0;{action}"),
                true,
                None,
            )
            .unwrap();
            let entry = write(&stage.path, "entry.mjs", &source, &mut allowed).unwrap();
            let bundled = bundle(&tools.esbuild, &stage.path, &entry, &allowed).unwrap();
            let (result, verdict) = script_tests::execute_worker_with_terminal_audit(
                &browser,
                &stage.path,
                &bundled,
                1,
                enabled,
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
                success,
                "enabled={enabled}: {action}: {result:#}\n{verdict:?}"
            );
            assert_eq!(result["fileAudits"], json!([]));
        }
    }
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
                &core(
                    capability
                        .adapter(cfg!(windows), false, false, &serde_json::json!({}))
                        .unwrap(),
                    true,
                ),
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
