// SPDX-License-Identifier: MIT
use super::*;
use std::{collections::BTreeSet, fmt::Write as _};

/// The five source-file rigs admitted in migration 53, each with the count of
/// its own run under the native driver (three runs, the same count each time).
const ADMITTED: [(&str, usize); 5] = [
    ("link", 443),
    ("sync-show", 28),
    ("sync-snapshot-collab", 24),
    ("sync-spaces-session", 79),
    ("docstore", 43),
];
/// The size of each rig's import closure: every module the rig reaches is
/// staged and pinned, and nothing else is.
const GRAPH: [usize; 5] = [8, 26, 26, 40, 12];
/// Rigs that register the reviewed TypeScript resolve hook and schedule real
/// timers under the reviewed Node event-loop profile.
const SESSION: [&str; 4] = [
    "sync-show",
    "sync-snapshot-collab",
    "sync-spaces-session",
    "docstore",
];
/// Rigs whose `Buffer.from`/`toString` use rides the reviewed byte-object bridge.
const BYTES: [&str; 2] = ["link", "sync-snapshot-collab"];

#[test]
fn previous_two_hundred_thirty_two_approval_tuples_order_and_measured_assertions_remain_exact() {
    let old = all().take(232).collect::<Vec<_>>();
    assert_eq!(old.len(), 232);
    assert_eq!(old.iter().map(|rig| rig.minimum).sum::<usize>(), 28338);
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
    // The first 229 of these tuples are the ones migration 52's own test pins,
    // in the same run; the last three are the two rigs of migration 51 and the
    // one of migration 52, named here so the hashed order is checked as well.
    let names = old.iter().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(
        &names[229..],
        ["convert/media", "slides-font-weight", "anim-elements"]
    );
    assert_eq!(
        super::super::hash(tuples),
        "062ee643b6278c202fd80a7dcc31f7494267648ea837d96451a0963fefe6a83f"
    );
}

#[test]
fn five_link_and_session_rigs_keep_complete_graphs_and_reviewed_profiles() {
    let names = all().map(|rig| rig.name).collect::<Vec<_>>();
    assert_eq!(names.len(), 237);
    assert_eq!(names.len(), names.iter().collect::<BTreeSet<_>>().len());
    assert_eq!(
        migration53::MIGRATION53
            .iter()
            .map(|r| r.name)
            .collect::<Vec<_>>(),
        ADMITTED.map(|(name, _)| name)
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for ((rig, ambient), graph) in migration53::MIGRATION53
        .iter()
        .zip([[] as [&str; 0]; 5])
        .zip(GRAPH)
    {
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
        assert!(paths.iter().all(|path| path.ends_with(".ts")));
        let session = SESSION.contains(&rig.name);
        // Every rig is terminal: its single exit call is the last statement.
        assert!(rig.terminal);
        assert_eq!(source.matches("process.exit(").count(), 1);
        assert!(source.trim_end().ends_with(final_exit_suffix(rig)));
        assert!(final_exit_suffix(rig).starts_with("process.exit(failures ? 1 : 0)"));
        assert_eq!(
            rig.minimum,
            ADMITTED
                .iter()
                .find(|(name, _)| *name == rig.name)
                .unwrap()
                .1
        );
        assert_eq!(ambient_keys(rig), ambient);
        assert_eq!(counter_names(rig), None);
        assert_eq!(counter_contract(rig), "checks/failures");
        assert_eq!(ts_hooks(rig), session);
        assert!(!css_hooks(rig));
        assert_eq!(event_loop(rig), session.then_some(15_000));
        assert_eq!(optional_reads(rig), &[] as &[&str]);
        assert!(declared_missing(rig).is_empty());
        assert!(source_adjustment(rig).is_none());
        assert_eq!(entry_adaptation(rig, &source).as_ref(), source.as_str());
        assert!(directory_rules(rig).is_empty());
        assert!(!assert_module(rig));
        assert!(!default_fs_namespace(rig));
        assert!(!cwd_context(rig));
        assert!(!cwd_required(rig));
        assert_eq!(byte_object(rig), BYTES.contains(&rig.name));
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
fn migration53_minimums_are_the_counts_of_the_native_runs() {
    // link 443, sync-show 28, sync-snapshot-collab 24, sync-spaces-session 79,
    // docstore 43.
    assert_eq!(
        migration53::MIGRATION53
            .iter()
            .map(|r| r.minimum)
            .sum::<usize>(),
        617
    );
}
