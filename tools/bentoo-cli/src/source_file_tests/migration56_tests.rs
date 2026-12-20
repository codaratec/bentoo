// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The one source-file rig admitted in migration 56, with the count of its own
/// run under the native driver (three runs, the same count each time).
const ADMITTED: [(&str, usize); 1] = [("dash-save-revisions", 41)];
/// The size of the rig's import closure: every module the rig reaches is
/// staged and pinned, and nothing else is. Two of them are stylesheets.
const GRAPH: [usize; 1] = [43];
const CSS: usize = 2;
/// Its one read is not a module of the closure: the rig reads the source of
/// the menu handler it does not stand up.
const READS: [&str; 1] = ["dash/src/saveui.ts"];

#[test]
fn previous_two_hundred_forty_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(240).collect::<Vec<_>>();
    assert_eq!(old.len(), 240);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 29096);
    let mut tuples = String::new();
    for rig in &old {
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
    // The one that follows the 239 tuples migration 55's own test pins is its
    // own admission, named here so the hashed order is checked as well.
    let names = old.iter().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(&names[239..], ["dash-recovery"]);
    assert_eq!(
        super::super::hash(tuples),
        "c938553af961d995015bb8dbfb2054e1da292db9c07dbbe262265ed431a7d566"
    );
}

#[test]
fn the_dash_save_revisions_rig_keeps_its_complete_graph_read_and_reviewed_profiles() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 283);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration56::MIGRATION56
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rig, graph) in migration56::MIGRATION56.iter().zip(GRAPH) {
        let source = std::fs::read_to_string(root.join(super::super::entry_path(rig))).unwrap();
        super::super::approval(&source, rig.pin).unwrap();
        for (path, pin) in rig.modules {
            super::super::approval(&std::fs::read_to_string(root.join(path)).unwrap(), pin)
                .unwrap();
        }
        // The staged graph is the whole closure, each module once, in order.
        assert_eq!(rig.modules.len(), graph, "{}", rig.name);
        let paths = rig
            .modules
            .iter()
            .map(|(path, _)| *path)
            .collect::<BTreeSet<_>>();
        assert_eq!(paths.len(), graph);
        assert!(paths
            .iter()
            .all(|path| path.ends_with(".ts") || path.ends_with(".css")));
        assert_eq!(
            paths.iter().filter(|path| path.ends_with(".css")).count(),
            CSS
        );
        // Its read is a separate declared input, outside the closure.
        assert_eq!(rig.reads, READS);
        for read in rig.reads {
            assert!(!paths.contains(read), "{read}");
        }
        // Not terminal: the exit only runs when its own `failures` counter is
        // non-zero, so the driver's manual completion publishes the counters
        // after the timer queue idles.
        assert!(!rig.terminal);
        assert_eq!(source.matches("process.exit(").count(), 1);
        assert!(source.trim_end().ends_with("if (failures) process.exit(1)"));
        assert_eq!(
            rig.minimum,
            ADMITTED
                .iter()
                .find(|(name, _)| *name == rig.name)
                .unwrap()
                .1
        );
        assert_eq!(ambient_keys(rig), [] as [&str; 0]);
        assert_eq!(counter_names(rig), None);
        assert_eq!(counter_contract(rig), "checks/failures");
        assert!(css_hooks(rig));
        assert!(!ts_hooks(rig));
        assert_eq!(event_loop(rig), Some(15_000));
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        assert!(directory_rules(rig).is_empty());
        assert!(!assert_module(rig));
        assert!(!default_fs_namespace(rig));
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        assert!(!byte_object(rig));
        assert!(!utf8_buffer(rig));
        assert!(!jsdom_refusal(rig));
        assert!(reviewed_skip_note(rig).is_none());
        assert!(!observed_profile(rig));
        assert!(!strict_assertions(rig));
        assert!(named_counter_profile(rig).is_none());
        assert!(!checks_only(rig));
        assert!(!byte_buffer(rig));
        assert!(!binary_fs(rig));
        assert!(binary_reads(rig).is_empty());
        assert!(!relative_alias(rig));
    }
}

#[test]
fn migration56_minimum_is_the_count_of_the_native_run() {
    assert_eq!(
        migration56::MIGRATION56
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        41
    );
}
