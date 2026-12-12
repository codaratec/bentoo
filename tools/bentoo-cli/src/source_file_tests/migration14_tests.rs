// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};
#[test]
fn all_previous_sixty_nine_office_approval_contracts_remain_byte_exact() {
    let old = all().take(69).collect::<Vec<_>>();
    assert_eq!(old.len(), 69);
    assert_eq!(old.iter().map(|r| r.minimum).sum::<usize>(), 3797);
    let mut text = String::new();
    for rig in old {
        assert!(!utf8_buffer(rig));
        writeln!(
            text,
            "{}\n{}\n{}\n{}\n{}",
            rig.name, rig.extension, rig.pin, rig.terminal, rig.minimum
        )
        .unwrap();
        for read in rig.reads {
            writeln!(text, "read:{read}").unwrap()
        }
        for (path, pin) in rig.modules {
            writeln!(text, "module:{path}:{pin}").unwrap()
        }
        writeln!(text, "--").unwrap();
    }
    assert_eq!(
        super::super::hash(text),
        "af496e2c4b39c6558732835483e80640e20bd07ee81c7de5446dedd7f9597e1e"
    );
}
#[test]
fn migration14_original_entries_keep_whole_sources_and_no_new_capabilities() {
    let names = all().map(|r| r.name).collect::<Vec<_>>();
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(all().take(71).count(), 69 + migration14::MIGRATION14.len());
    assert_eq!(
        migration14::MIGRATION14
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        vec!["type-micro", "spaces-model"]
    );
    for rig in migration14::MIGRATION14 {
        assert_eq!(rig.extension, "ts");
        assert_eq!(rig.pin.len(), 64);
        assert!(rig.minimum > 1);
        assert_eq!(
            rig.minimum,
            if rig.name == "type-micro" { 66 } else { 1678 }
        );
        assert!(!rig.modules.is_empty());
        assert_eq!(
            ambient_keys(rig),
            if rig.name == "spaces-model" {
                &["TZ"][..]
            } else {
                &[][..]
            }
        );
        assert!(!css_hooks(rig));
        assert!(observed_helper(rig).is_none());
        assert!(!cwd_context(rig));
        assert!(declared_missing(rig).is_empty());
        assert_eq!(default_fs_namespace(rig), rig.name == "spaces-model");
        assert_eq!(utf8_buffer(rig), rig.name == "spaces-model");
        if rig.name == "type-micro" {
            assert_eq!(rig.reads.len(), 3);
            assert_eq!(rig.minimum, 66);
        }
        if rig.name == "spaces-model" {
            assert_eq!(rig.minimum, 1678);
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
            assert_eq!(source.matches("Buffer.").count(), 1);
            assert!(source.contains("Buffer.byteLength(svg) < 2048"));
            assert_eq!(directory_rules(rig).len(), 1);
            assert_eq!(directory_rules(rig)[0].path, "spaces/src");
            assert!(directory_rules(rig)[0].recursive);
            assert_eq!(directory_rules(rig)[0].extensions, &["ts", "css"]);
        }
        if rig.name != "spaces-model" {
            assert!(directory_rules(rig).is_empty());
        }
        if rig.terminal {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
            assert_eq!(source.matches("process.exit(").count(), 1);
            assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
        }
    }
    assert_eq!(all().take(71).map(|r| r.minimum).sum::<usize>(), 5541);
    // `type-i18n` evaluates Function, which we still do not pretend to emulate:
    // the worker's CSP refuses string evaluation (no unsafe-eval), which a
    // native run of the rig confirms. `spaces-undo` needed the real timer
    // Store.runEdit starts, and migration 43 admitted it once the reviewed
    // event-loop profile kept that timer real.
}
