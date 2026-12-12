// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

#[test]
fn previous_seventy_nine_approvals_order_and_measured_assertions_remain_exact() {
    let previous = all().take(79).collect::<Vec<_>>();
    assert_eq!(previous.len(), 79);
    assert_eq!(previous.iter().map(|rig| rig.minimum).sum::<usize>(), 6296);
    let mut tuples = String::new();
    for rig in previous {
        writeln!(
            tuples,
            "{}\n{}\n{}\n{}\n{}",
            rig.name, rig.extension, rig.pin, rig.terminal, rig.minimum
        )
        .unwrap();
        for read in rig.reads {
            writeln!(tuples, "read:{read}").unwrap();
        }
        for (path, pin) in rig.modules {
            writeln!(tuples, "module:{path}:{pin}").unwrap();
        }
        writeln!(tuples, "--").unwrap();
    }
    assert_eq!(
        super::super::hash(tuples),
        "e84b59bab238468292187c2702b6cb7699a7179e89248d6e644d4c0b5899ccb2"
    );
}
#[test]
fn four_complete_cpu_format_and_language_rigs_keep_all_sources_and_no_host_extensions() {
    let names = all().take(83).map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 83);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration18::MIGRATION18
            .iter()
            .map(|rig| rig.name)
            .collect::<Vec<_>>(),
        ["doc-layout", "tokenize", "codediff", "locale-resolve"]
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rig in migration18::MIGRATION18 {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        let (minimum, modules, terminal) = match rig.name {
            "doc-layout" => (12, 6, true),
            "tokenize" => (95, 1, true),
            "codediff" => (16, 2, true),
            "locale-resolve" => (12, 3, false),
            _ => unreachable!(),
        };
        assert_eq!(rig.minimum, minimum);
        assert_eq!(rig.modules.len(), modules);
        assert_eq!(rig.terminal, terminal);
        assert_eq!(
            rig.reads,
            if rig.name == "doc-layout" {
                &["kernel/src/save.ts"][..]
            } else {
                &[][..]
            }
        );
        assert!(ambient_keys(rig).is_empty());
        assert!(!cwd_context(rig));
        assert!(!utf8_buffer(rig));
        assert!(!default_fs_namespace(rig));
        assert!(!css_hooks(rig));
        assert!(!strict_assertions(rig));
        assert!(source_adjustment(rig).is_none());
        assert!(named_counter_profile(rig).is_none());
        assert!(observed_helper(rig).is_none());
        assert!(directory_rules(rig).is_empty());
        assert!(optional_reads(rig).is_empty());
        assert!(declared_missing(rig).is_empty());
        if rig.terminal {
            assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
        }
        assert!(counter_contract(rig).starts_with("observed "));
    }
}
