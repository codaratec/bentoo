// SPDX-License-Identifier: MIT
use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

/// The five source-file rigs admitted in migration 21, with the assertion
/// count each printed both under its original Node runtime and natively.
const ADMITTED: [(&str, usize); 5] = [
    ("layouts", 9),
    ("slides-code-fence", 41),
    ("slides-contrast", 17),
    ("slides-countup-number", 30),
    ("slides-paint", 11),
];

#[test]
fn previous_one_hundred_four_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(104).collect::<Vec<_>>();
    assert_eq!(old.len(), 104);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 7641);
    let mut tuples = String::new();
    for rig in old {
        writeln!(
            tuples,
            "{}\n{}\n{}\n{}\n{}",
            rig.name, rig.extension, rig.pin, rig.terminal, rig.minimum
        )
        .unwrap();
        for path in rig.reads {
            writeln!(tuples, "read:{path}").unwrap();
        }
        for (path, pin) in rig.modules {
            writeln!(tuples, "module:{path}:{pin}").unwrap();
        }
        writeln!(tuples, "--").unwrap();
    }
    assert_eq!(
        super::super::hash(tuples),
        "3db678f1c1c8fcf937c7806e68da57db0712ad6951878fd64abf79ed92d6577d"
    );
}

#[test]
fn five_rigs_keep_complete_original_graphs_and_their_reviewed_profiles() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 221);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration21::MIGRATION21
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sources: BTreeMap<&str, String> = migration21::MIGRATION21
        .iter()
        .map(|rig| {
            (
                rig.name,
                std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap(),
            )
        })
        .collect();
    for rig in migration21::MIGRATION21 {
        let source = &sources[rig.name];
        super::super::approval(source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        // layouts's reviewed final exit is conditional, so its success never
        // reaches the approved terminal-exit protocol: it completes manually.
        assert_eq!(rig.terminal, rig.name != "layouts");
        assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
        assert_eq!(source.matches("process.exit(").count(), 1);
        assert_eq!(
            rig.minimum,
            ADMITTED
                .iter()
                .find(|(name, _)| *name == rig.name)
                .map(|(_, minimum)| *minimum)
                .unwrap()
        );
    }
    // The reviewed profiles the five admissions run with.
    for name in [
        "layouts",
        "slides-code-fence",
        "slides-contrast",
        "slides-paint",
    ] {
        let rig = registry_all_by_name(name);
        assert!(!ts_hooks(rig), "{name} needs no hook registration");
        assert!(
            event_loop(rig).is_none(),
            "{name} needs no event-loop profile"
        );
        assert!(!css_hooks(rig), "{name} imports no CSS");
        assert!(rig.reads.is_empty(), "{name} reads no declared file");
    }
    let countup = registry_all_by_name("slides-countup-number");
    assert!(ts_hooks(countup));
    assert!(event_loop(countup).is_none());
    assert!(!css_hooks(countup));
    assert_eq!(countup.reads, &["slides/src/present.ts"]);
}

#[test]
fn migration21_minimums_match_the_original_node_trace() {
    // Recorded from the unchanged rigs under their original Node runtime:
    // layouts 9, slides-code-fence 41, slides-contrast 17 (bundled per its own
    // documented command), slides-countup-number 30, slides-paint 11.
    let sum: usize = migration21::MIGRATION21.iter().map(|rig| rig.minimum).sum();
    assert_eq!(sum, 108);
}

fn registry_all_by_name(name: &str) -> &'static Rig {
    all()
        .find(|rig| rig.name == name)
        .unwrap_or_else(|| panic!("rig {name} is registered"))
}
